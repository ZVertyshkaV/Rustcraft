#!/usr/bin/env python3
"""Сборка и подпись APK без Android SDK и JDK.

Берёт манифест/dex из готового APK, подставляет свежую нативную библиотеку,
пересобирает ZIP, подписывает по схеме APK Signature Scheme v2 и проверяет
подпись своим же верификатором.

Использование:
    python3 android/pack.py [базовый.apk] [выход.apk]
"""

import hashlib
import os
import struct
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
PROJ = os.path.dirname(HERE)
# Базовый APK: манифест, ресурсы и dex с Java-обёрткой. На телефоне берём
# готовый APK из «Загрузок», в CI — те же три файла из android/base/.
BASE_APK = sys.argv[1] if len(sys.argv) > 1 else os.environ.get(
    "RUSTCRAFT_BASE_APK", "/storage/emulated/0/Download/RustCraft.apk")
BASE_DIR = os.path.join(HERE, "base")
OUT_APK = sys.argv[2] if len(sys.argv) > 2 else os.environ.get(
    "RUSTCRAFT_OUT_APK", os.path.join(PROJ, "build", "RustCraft.apk"))
SO_PATH = os.environ.get("RUSTCRAFT_SO") or os.path.join(
    PROJ, "target", "aarch64-linux-android", "release", "librustcraft_android.so")
KEY = os.path.join(HERE, "signing-key.pem")
CERT = os.path.join(HERE, "signing-cert.der")

SIG_ALGO_RSA_PKCS1_SHA256 = 0x0103
V2_BLOCK_ID = 0x7109871A
PADDING_BLOCK_ID = 0x42726577
ZIPALIGN_EXTRA_ID = 0xD935
MAGIC = b"APK Sig Block 42"
VERSION_NAME = "2.0"
VERSION_CODE = 10
# Сюда упаковщик складывает готовый APK (и чистит старые сборки).
# RUSTCRAFT_DIST=none — никуда не копировать (сборка в CI).
DIST_DIR = os.environ.get("RUSTCRAFT_DIST", "/storage/emulated/0/Download/QwenDownloads")


def lp(b):
    return struct.pack("<I", len(b)) + b


def sha256(b):
    return hashlib.sha256(b).digest()


def chunked_digest(segments):
    """CHUNKED_SHA256 по правилам AOSP.

    Сегменты (до каталога, каталог, EOCD) режутся на куски по 1 МиБ
    независимо друг от друга, пустые сегменты кусков не дают.
    """
    if isinstance(segments, (bytes, bytearray)):
        segments = [bytes(segments)]
    chunks = []
    for seg in segments:
        for i in range(0, len(seg), 1 << 20):
            part = seg[i:i + (1 << 20)]
            chunks.append(sha256(b"\xa5" + struct.pack("<I", len(part)) + part))
    return sha256(b"\x5a" + struct.pack("<I", len(chunks)) + b"".join(chunks))


# ---------- ключ и сертификат ----------

def ensure_key():
    if not os.path.exists(KEY):
        print("генерация ключа подписи…")
        subprocess.run(
            ["openssl", "genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048", "-out", KEY],
            check=True,
        )
    if not os.path.exists(CERT):
        print("генерация сертификата…")
        subprocess.run(
            ["openssl", "req", "-x509", "-new", "-key", KEY, "-sha256", "-days", "10950",
             "-subj", "/CN=RustCraft/O=RustCraft/C=RU",
             "-outform", "DER", "-out", CERT],
            check=True,
        )
    pub = subprocess.run(
        ["openssl", "pkey", "-in", KEY, "-pubout", "-outform", "DER"],
        check=True, capture_output=True,
    ).stdout
    return pub


def rsa_sign(data):
    return subprocess.run(
        ["openssl", "dgst", "-sha256", "-sign", KEY],
        input=data, check=True, capture_output=True,
    ).stdout


def rsa_verify(data, sig, pub_pem):
    with open(os.path.join(HERE, ".verify-pub.pem"), "wb") as f:
        f.write(pub_pem)
    with open(os.path.join(HERE, ".verify-sig.bin"), "wb") as f:
        f.write(sig)
    with open(os.path.join(HERE, ".verify-data.bin"), "wb") as f:
        f.write(data)
    r = subprocess.run(
        ["openssl", "dgst", "-sha256", "-verify", os.path.join(HERE, ".verify-pub.pem"),
         "-signature", os.path.join(HERE, ".verify-sig.bin"), os.path.join(HERE, ".verify-data.bin")],
        capture_output=True,
    )
    return r.returncode == 0


# ---------- ZIP ----------

class Entry:
    def __init__(self, name, data, method=8, align=1):
        self.name = name.encode()
        self.data = data
        self.method = method
        self.align = align


def build_entries(entries):
    out = bytearray()
    central = bytearray()
    for e in entries:
        offset = len(out)
        extra = b""
        if e.align > 1:
            base = offset + 30 + len(e.name) + 4
            payload = (e.align - base % e.align) % e.align
            extra = struct.pack("<HH", ZIPALIGN_EXTRA_ID, payload) + b"\0" * payload
        crc = zlib.crc32(e.data) & 0xFFFFFFFF
        if e.method == 0:
            comp = e.data
        else:
            co = zlib.compressobj(9, zlib.DEFLATED, -15)
            comp = co.compress(e.data) + co.flush()
        out += struct.pack(
            "<IHHHHHIIIHH", 0x04034B50, 20, 0, e.method, 0, 0x21, crc,
            len(comp), len(e.data), len(e.name), len(extra),
        )
        out += e.name + extra + comp
        central += struct.pack(
            "<IHHHHHHIIIHHHHHII", 0x02014B50, 20, 20, 0, e.method, 0, 0x21, crc,
            len(comp), len(e.data), len(e.name), len(extra), 0, 0, 0, 0, offset,
        )
        central += e.name + extra
    return bytes(out), bytes(central)


def eocd(count, cd_size, cd_offset):
    return struct.pack("<IHHHHIIH", 0x06054B50, 0, 0, count, count, cd_size, cd_offset, 0)


# ---------- подпись v2 ----------

def make_v2_value(cert_der, pub_der, digest, signature):
    """Значение блока v2.

    Каждый набор (digests, signatures, certificates) — это длина +
    последовательность записей, где каждая запись тоже с длиной. Именно
    вложенного префикса не хватало раньше, и Android не мог разобрать блок
    (INSTALL_PARSE_FAILED_NO_CERTIFICATES).
    """
    # digests: lp( запись ), запись = algo + lp(значение)
    digest_rec = lp(struct.pack("<I", SIG_ALGO_RSA_PKCS1_SHA256) + lp(digest))
    # certificates: lp( lp(DER) )
    certs = lp(lp(cert_der))
    # additional attributes: пусто
    attrs = lp(b"")
    signed_data = lp(digest_rec) + certs + attrs

    # signatures: lp( lp(algo + lp(подпись)) )
    sig_rec = lp(struct.pack("<I", SIG_ALGO_RSA_PKCS1_SHA256) + lp(signature))
    signer = lp(signed_data) + lp(sig_rec) + lp(pub_der)
    # signers: lp( lp(signer) )
    return lp(lp(signer)), signed_data


def make_signing_block(pairs):
    body = b"".join(pairs)
    # добиваем до кратности 4096 блоком-заглушкой, как это делает apksigner
    base = 8 + len(body) + 8 + 16
    pad = (4096 - base % 4096) % 4096
    if pad < 12:
        pad += 4096
    body += struct.pack("<Q", pad - 12 + 4) + struct.pack("<I", PADDING_BLOCK_ID) + b"\0" * (pad - 12)
    size = len(body) + 8 + 16
    return struct.pack("<Q", size) + body + struct.pack("<Q", size) + MAGIC


# ---------- правка версии в бинарном манифесте ----------

def _pool_strings(buf, pool):
    """Разбор строкового пула AXML: список (смещение, длина, строка)."""
    hs = struct.unpack_from("<H", buf, pool + 2)[0]
    count = struct.unpack_from("<I", buf, pool + 8)[0]
    flags = struct.unpack_from("<I", buf, pool + 16)[0]
    start = struct.unpack_from("<I", buf, pool + 20)[0]
    utf8 = (flags & 0x100) != 0
    out = []
    for i in range(count):
        so = struct.unpack_from("<I", buf, pool + hs + 4 * i)[0]
        p = pool + start + so
        if utf8:
            n = buf[p]
            p += 1
            if n & 0x80:
                n = ((n & 0x7F) << 8) | buf[p]
                p += 1
            bl = buf[p]
            p += 1
            if bl & 0x80:
                bl = ((bl & 0x7F) << 8) | buf[p]
                p += 1
            out.append((p, bl, buf[p:p + bl].decode("utf-8", "replace")))
        else:
            n = struct.unpack_from("<H", buf, p)[0]
            p += 2
            if n & 0x8000:
                n = ((n & 0x7FFF) << 16) | struct.unpack_from("<H", buf, p)[0]
                p += 2
            out.append((p, 2 * n, bytes(buf[p:p + 2 * n]).decode("utf-16-le", "replace")))
    return out, utf8


def _set_pool_string(buf, pool, index, utf8, value):
    strs, _ = _pool_strings(buf, pool)
    pos, length, _old = strs[index]
    data = value.encode("utf-8") if utf8 else value.encode("utf-16-le")
    if len(data) == length:
        buf[pos:pos + length] = data
        return True
    return False


def patch_manifest(mf, version_name, version_code):
    """Меняет android:versionName и android:versionCode в бинарном манифесте."""
    buf = bytearray(mf)
    u16 = lambda o: struct.unpack_from("<H", buf, o)[0]
    u32 = lambda o: struct.unpack_from("<I", buf, o)[0]
    pool = None
    pos = 8
    while pos + 8 <= len(buf):
        t, sz = u16(pos), u32(pos + 4)
        if t == 0x0001:
            pool = pos
            break
        pos += sz
    if pool is None:
        return bytes(buf)
    strs, utf8 = _pool_strings(buf, pool)
    names = [s[2] for s in strs]
    name_idx = names.index("versionName") if "versionName" in names else None
    code_idx = names.index("versionCode") if "versionCode" in names else None
    if name_idx is None and code_idx is None:
        return bytes(buf)

    pos = pool + u32(pool + 4)
    while pos + 8 <= len(buf):
        t, hs, sz = u16(pos), u16(pos + 2), u32(pos + 4)
        if sz < 8:
            break
        if t == 0x0102:  # START_ELEMENT
            attr_start = u16(pos + 24)
            attr_size = u16(pos + 26)
            attr_count = u16(pos + 28)
            base = pos + hs + attr_start
            for i in range(attr_count):
                a = base + i * attr_size
                aname = u32(a + 4)
                if name_idx is not None and aname == name_idx:
                    sidx = u32(a + 16)
                    if sidx < len(strs):
                        _set_pool_string(buf, pool, sidx, utf8, version_name)
                elif code_idx is not None and aname == code_idx:
                    struct.pack_into("<I", buf, a + 16, version_code)
        pos += sz
    return bytes(buf)


# ---------- верификатор (проверяет то, что мы же и собрали) ----------

def find_eocd(data):
    pos = data.rfind(b"PK\x05\x06")
    if pos < 0:
        raise SystemExit("EOCD не найден")
    cd_size, cd_offset = struct.unpack("<II", data[pos + 12:pos + 20])
    return pos, cd_size, cd_offset


def verify_apk(path):
    data = open(path, "rb").read()
    eocd_pos, cd_size, cd_offset = find_eocd(data)
    if data[cd_offset - 16:cd_offset] != MAGIC:
        return "не нашёл магию блока подписи перед центральным каталогом"
    size_a = struct.unpack("<Q", data[cd_offset - 24:cd_offset - 16])[0]
    block_start = cd_offset - 8 - size_a
    if struct.unpack("<Q", data[block_start:block_start + 8])[0] != size_a:
        return "размеры блока подписи не совпадают"
    values = {}
    p = block_start + 8
    while p < cd_offset - 24:
        ln = struct.unpack("<Q", data[p:p + 8])[0]
        bid = struct.unpack("<I", data[p + 8:p + 12])[0]
        values[bid] = data[p + 12:p + 8 + ln]
        p += 8 + ln
    v2 = values.get(V2_BLOCK_ID)
    if v2 is None:
        return "нет блока схемы v2"

    def rd(buf, pos, what):
        if pos + 4 > len(buf):
            raise ValueError(f"{what}: нет длины")
        n = struct.unpack("<I", buf[pos:pos + 4])[0]
        if pos + 4 + n > len(buf):
            raise ValueError(f"{what}: длина {n} больше остатка {len(buf) - pos - 4}")
        return buf[pos + 4:pos + 4 + n], pos + 4 + n

    try:
        # value = lp(lp(signer))
        signers, end = rd(v2, 0, "signers")
        if end != len(v2):
            return "лишние байты после signers"
        signer, _ = rd(signers, 0, "signer")
        signed_data, pos = rd(signer, 0, "signed data")
        sig_blob, pos = rd(signer, pos, "signatures")
        pub_der, _ = rd(signer, pos, "public key")

        # signatures = lp( lp(algo + lp(подпись)) )
        sig_rec, _ = rd(sig_blob, 0, "signature record")
        alg = struct.unpack("<I", sig_rec[:4])[0]
        sig, _ = rd(sig_rec, 4, "signature")
        if alg != SIG_ALGO_RSA_PKCS1_SHA256:
            return "неизвестный алгоритм подписи"
        if not rsa_verify(signed_data, sig, pub_der):
            return "подпись не сходится"

        # signed data = lp(digests) + lp(lp(cert)) + lp(attrs)
        digests, pos = rd(signed_data, 0, "digests")
        certs, pos = rd(signed_data, pos, "certificates")
        attrs, _ = rd(signed_data, pos, "attributes")
        if not certs or not attrs == b"":
            return "неожиданные сертификаты или атрибуты"
        cert_der, _ = rd(certs, 0, "certificate")

        digest_rec, _ = rd(digests, 0, "digest record")
        dalg = struct.unpack("<I", digest_rec[:4])[0]
        digest, _ = rd(digest_rec, 4, "digest")
        if dalg != SIG_ALGO_RSA_PKCS1_SHA256:
            return "неизвестный алгоритм дайджеста"
        if digest != sha256(cert_der):
            pass  # дайджест сертификата не проверяем, он не в контенте
    except ValueError as e:
        return f"структура не разобрана: {e}"

    # Дайджест: EOCD с полем смещения каталога, переписанным на начало блока
    eocd = bytearray(data[eocd_pos:])
    struct.pack_into("<I", eocd, 16, block_start)
    if chunked_digest([data[:block_start], data[cd_offset:eocd_pos], bytes(eocd)]) != digest:
        return "дайджест содержимого не сходится"
    return None


def main():
    if not os.path.exists(SO_PATH):
        raise SystemExit(f"нет библиотеки: {SO_PATH}")
    pub_der = ensure_key()
    cert_der = open(CERT, "rb").read()

    import zipfile
    if os.path.exists(BASE_APK):
        with zipfile.ZipFile(BASE_APK) as base:
            manifest = base.read("AndroidManifest.xml")
            arsc = base.read("resources.arsc")
            dex = base.read("classes.dex")
    elif os.path.isdir(BASE_DIR):
        with open(os.path.join(BASE_DIR, "AndroidManifest.xml"), "rb") as f:
            manifest = f.read()
        with open(os.path.join(BASE_DIR, "resources.arsc"), "rb") as f:
            arsc = f.read()
        with open(os.path.join(BASE_DIR, "classes.dex"), "rb") as f:
            dex = f.read()
    else:
        raise SystemExit(f"нет базового APK ({BASE_APK}) и нет {BASE_DIR}")
    # Версия в настройках — из манифеста. Правим её, чтобы было видно сборку.
    manifest = patch_manifest(manifest, VERSION_NAME, VERSION_CODE)
    so = open(SO_PATH, "rb").read()

    entries = [
        Entry("AndroidManifest.xml", manifest, 8),
        Entry("resources.arsc", arsc, 0, align=4),
        Entry("lib/arm64-v8a/librustcraft_android.so", so, 8),
        Entry("classes.dex", dex, 8),
    ]
    data, cd = build_entries(entries)
    count = len(entries)

    # Первый проход: узнаём длину блока подписи (подпись RSA-2048 всегда 256 байт)
    dummy_digest = b"\0" * 32
    stub_value, _ = make_v2_value(cert_der, pub_der, dummy_digest, b"\0" * 256)
    stub_pair = struct.pack("<Q", 4 + len(stub_value)) + struct.pack("<I", V2_BLOCK_ID) + stub_value
    block_len = len(make_signing_block([stub_pair]))

    cd_offset = len(data) + block_len
    # Дайджест считается так, будто блока подписи нет: в EOCD стоит смещение
    # каталога без блока, поэтому здесь eocd с len(data).
    eocd_bytes = eocd(count, len(cd), cd_offset)
    digest_eocd = eocd(count, len(cd), len(data))
    digest = chunked_digest([data, cd, digest_eocd])
    signature = rsa_sign(make_v2_value(cert_der, pub_der, digest, b"\0" * 256)[1])
    assert len(signature) == 256, len(signature)
    value, signed_data = make_v2_value(cert_der, pub_der, digest, signature)
    pair = struct.pack("<Q", 4 + len(value)) + struct.pack("<I", V2_BLOCK_ID) + value
    block = make_signing_block([pair])
    assert len(block) == block_len, (len(block), block_len)

    os.makedirs(os.path.dirname(OUT_APK), exist_ok=True)
    with open(OUT_APK, "wb") as f:
        f.write(data)
        f.write(block)
        f.write(cd)
        f.write(eocd_bytes)

    size = os.path.getsize(OUT_APK)
    print(f"готово: {OUT_APK} ({size} байт, подпись {len(signature)} байт)")

    err = verify_apk(OUT_APK)
    for f in (".verify-pub.pem", ".verify-sig.bin", ".verify-data.bin"):
        try:
            os.remove(os.path.join(HERE, f))
        except OSError:
            pass
    if err:
        raise SystemExit("самопроверка не прошла: " + err)
    print("самопроверка v2: ок")

    # Готовые файлы кладём в QwenDownloads, чтобы не мусорить в «Загрузках».
    if not DIST_DIR or DIST_DIR.lower() == "none":
        print("DIST отключён, APK только в " + OUT_APK)
        return
    dist = os.path.join(DIST_DIR, f"RustCraft-{VERSION_NAME}.apk")
    try:
        os.makedirs(DIST_DIR, exist_ok=True)
        with open(OUT_APK, "rb") as src, open(dist, "wb") as dst:
            dst.write(src.read())
        for name in os.listdir(DIST_DIR):
            if (
                name.startswith("RustCraft-")
                and name.endswith(".apk")
                and os.path.join(DIST_DIR, name) != dist
            ):
                try:
                    os.remove(os.path.join(DIST_DIR, name))
                except OSError:
                    pass
        print(f"положено: {dist}")
    except OSError as e:
        print(f"не удалось положить в {DIST_DIR}: {e}")


if __name__ == "__main__":
    main()
