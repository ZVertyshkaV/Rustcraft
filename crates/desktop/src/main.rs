//! Инструменты разработки: снимок кадра, генерация PNG-атласа, тест мира.

use rustcraft_core::*;
use rustcraft_core::player;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("shot");
    match cmd {
        "shot" => shot(),"view" => view_test(),
        "atlas" => atlas(),
        "probe" => probe(),
        "probe2" => probe2(),
        "probe3" => probe3(),
        "probe4" => probe4(),
        "probe6" => probe6(),
        "probe7" => probe7(),"probe8" => probe8(),"probe9" => probe9(),"probe10" => probe10(),"probe11" => probe11(),"probe12" => probe12(),"probe13" => probe13(),"probe14" => probe14(),"probe15" => probe15(),"beauty" => beauty(),
        other => {
            eprintln!("неизвестная команда: {other}");
        }
    }
}

fn probe() {
    let game = Game::new(1337);
    let p = game.player.pos;
    println!("spawn pos {:?} yaw {} pitch {}", p, game.player.yaw, game.player.pitch);
    println!("eye {:?} dir {:?}", game.player.eye(), game.player.dir());
    println!("vp {:?}", game.view_proj());
    let hit = player::raycast(&game.world, game.player.eye(), game.player.dir(), 12.0);
    match hit { Some(h)=>println!("hit {:?} block {}", (h.x,h.y,h.z), h.block), None=>println!("hit none") }
    // Точка на 3 метра перед камерой
    let e = game.player.eye();
    let d = game.player.dir();
    let p3 = [e.x + d.x*3.0, e.y + d.y*3.0, e.z + d.z*3.0];
    let vp = game.view_proj();
    let clip = [
        vp[0]*p3[0] + vp[4]*p3[1] + vp[8]*p3[2] + vp[12],
        vp[1]*p3[0] + vp[5]*p3[1] + vp[9]*p3[2] + vp[13],
        vp[2]*p3[0] + vp[6]*p3[1] + vp[10]*p3[2] + vp[14],
        vp[3]*p3[0] + vp[7]*p3[1] + vp[11]*p3[2] + vp[15],
    ];
    println!("clip {:?} ndc {:?}", clip, (clip[0]/clip[3], clip[1]/clip[3]));
    println!("column_top at spawn: {}", game.world.column_top(p.x as i32, p.z as i32));
    let mut cnt = 0;
    for c in game.world.chunks.values() { if c.opaque_mesh.is_some() { cnt+=1; } }
    println!("chunks with mesh: {cnt} of {}", game.world.chunks.len());
}
fn probe2() {
    // 1) Проверка матриц: точка перед камерой должна быть в центре экрана
    let eye = math::V3::new(0.0, 0.0, 0.0);
    let v = math::view(eye, 0.0, 0.0);
    let p = math::perspective(70f32.to_radians(), 16.0/9.0, 0.08, 260.0);
    let vp = math::mul(&p, &v);
    let pts = [[0.0f32,0.0,-5.0],[1.0,0.0,-5.0],[0.0,1.0,-5.0]];
    for q in pts {
        let c = [vp[0]*q[0]+vp[4]*q[1]+vp[8]*q[2]+vp[12],
                 vp[1]*q[0]+vp[5]*q[1]+vp[9]*q[2]+vp[13],
                 vp[2]*q[0]+vp[6]*q[1]+vp[10]*q[2]+vp[14],
                 vp[3]*q[0]+vp[7]*q[1]+vp[11]*q[2]+vp[15]];
        println!("pt {:?} -> w={} ndc=({:.3},{:.3})", q, c[3], c[0]/c[3], c[1]/c[3]);
    }
    // 2) Проверка мира: сколько блоков на срезе
    let game = Game::new(1337);
    let mut solid = 0;
    for x in -16..16 { for z in -16..16 { if game.world.get(x, 33, z) != 0 { solid += 1; } } }
    println!("solid at y=33: {}", solid);
    for y in [30, 32, 33, 34, 35] {
        println!("y={} block at (0,{})={}", y, y, game.world.get(0, y, 0));
    }
}
fn probe3() {
    let mut game = Game::new(1337);
    game.world.ensure_around(game.player.pos.x, game.player.pos.z, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(960.0, 540.0);
    game.player.pos.y += 6.0;
    game.player.pitch = -0.25;
    game.time = 0.3;
    let img = render_soft(&mut game, 960, 540);
    let mut sum = [0f64; 3];
    let mut mn = [255u8; 3];
    for i in 0..(960*540) {
        for c in 0..3 {
            sum[c] += img.px[i*3+c] as f64;
            if img.px[i*3+c] < mn[c] { mn[c] = img.px[i*3+c]; }
        }
    }
    let n = (960*540) as f64;
    println!("avg {:?} min {:?}", [sum[0]/n, sum[1]/n, sum[2]/n], mn);
    for (x,y) in [(480,520),(480,400),(100,500),(900,520),(480,270)] {
        let i = y*960+x;
        println!("px ({x},{y}) = {:?}", &img.px[i*3..i*3+3]);
    }
    // Прямая проверка текстуры травы
    let a = &game.atlas;
    let ti = 0; // тайл 0
    println!("tile0 px {:?}", &a[ti*4..ti*4+4]);
    // Проверка света чанка у спавна
    let c = game.world.chunk(0,0).unwrap();
    println!("dirty={} opaque_verts={:?}", c.dirty, c.opaque_mesh.as_ref().map(|m| m.len()));
    // разбор первых вершин
    if let Some(m) = &c.opaque_mesh {
        for k in 0..3 {
            let b = k*8;
            println!("vert {} pos {:?} uv {:?} light {:?}", k, &m[b..b+3], &m[b+3..b+5], &m[b+5..b+8]);
        }
    }
}
fn probe4() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(480.0, 270.0);
    game.player.pos = math::V3::new(0.5, 60.0, 0.5);
    game.player.yaw = 0.0;
    game.player.pitch = -1.2;
    game.time = 0.5;
    println!("amb={} sky={:?}", game.ambient(), game.sky_color());
    let img = render_soft(&mut game, 480, 270);
    img.write_ppm(std::path::Path::new("top.ppm")).unwrap();
    println!("top.ppm written");
}
fn probe6() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(480.0, 270.0);
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    game.time = 0.5;
    println!("amb={}", game.ambient());
    // Найдём меш чанка (0,0) и выведем несколько вершин с полным разбором
    let c = game.world.chunk(0,0).unwrap();
    let m = c.opaque_mesh.as_ref().unwrap();
    println!("verts={} chанк(0,0)", m.len()/8);
    for k in 0..4 {
        let b = k*8;
        println!("  v{} pos=({:.0},{:.0},{:.0}) uv=({:.3},{:.3}) shade={:.2} sky={:.2} emit={:.2}",
            k, m[b], m[b+1], m[b+2], m[b+3], m[b+4], m[b+5], m[b+6], m[b+7]);
    }
    let img = render_soft(&mut game, 480, 270);
    println!("px center = {:?}", &img.px[(135*480+240)*3..(135*480+240)*3+3]);
}
fn probe7() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(480.0, 270.0);
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    game.time = 0.5;
    let vp = game.view_proj();
    // Точка на поверхности прямо под игроком и впереди
    for (label, p) in [("под ногами", [0.5f32, 33.0, 0.5]), ("впереди", [0.5, 33.0, -6.0]), ("дальше", [0.5, 33.0, -20.0])] {
        let c = [vp[0]*p[0]+vp[4]*p[1]+vp[8]*p[2]+vp[12],
                 vp[1]*p[0]+vp[5]*p[1]+vp[9]*p[2]+vp[13],
                 vp[2]*p[0]+vp[6]*p[1]+vp[10]*p[2]+vp[14],
                 vp[3]*p[0]+vp[7]*p[1]+vp[11]*p[2]+vp[15]];
        let sx = (c[0]/c[3]*0.5+0.5)*480.0;
        let sy = (1.0-(c[1]/c[3]*0.5+0.5))*270.0;
        println!("{label}: w={:.1} экран=({:.0},{:.0})", c[3], sx, sy);
    }
    let img = render_soft(&mut game, 480, 270);
    for (x,y) in [(240,140),(240,200),(240,260),(100,250),(400,250)] {
        let i=(y*480+x)*3;
        println!("px({x},{y})={:?}", &img.px[i..i+3]);
    }
}
fn probe8() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    game.time = 0.5;
    let img = render_soft(&mut game, 320, 180);
    println!("центр-низ px {:?}", &img.px[(160*320+160)*3..(160*320+160)*3+3]);
}
fn probe9() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    let c = game.world.chunk(0,0).unwrap();
    let m = c.opaque_mesh.as_ref().unwrap();
    let mut ymin = f32::MAX; let mut ymax = f32::MIN;
    let mut i = 0;
    while i + 8 <= m.len() { ymin = ymin.min(m[i+1]); ymax = ymax.max(m[i+1]); i += 8; }
    println!("y диапазон меша: {:.0}..{:.0}", ymin, ymax);
    println!("column_top(0,0)={} column_top(5,5)={}", game.world.column_top(0,0), game.world.column_top(5,5));
    println!("блоки: y=0:{:?} y=33:{:?} y=34:{:?}", game.world.get(0,0,0), game.world.get(0,33,0), game.world.get(0,34,0));
}
fn probe10() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    let c = game.world.chunk(0,0).unwrap();
    let m = c.opaque_mesh.as_ref().unwrap();
    let mut top_faces = 0; let mut under_faces = 0; let mut other = 0;
    let mut i = 0;
    while i + 24 <= m.len() {
        let y0 = m[i+1]; let y1 = m[i+9]; let y2 = m[i+17];
        let s0 = m[i+5]; // shade
        if (y0 - y1).abs() < 0.01 && (y1 - y2).abs() < 0.01 {
            if s0 > 0.95 { top_faces += 1; } else if s0 < 0.55 { under_faces += 1; } else { other += 1; }
        }
        i += 24;
    }
    println!("граней вверх(ярких)={} вниз(тёмных)={} боковых(ср)={}", top_faces, under_faces, other);
    println!("всего вершин {}", m.len()/8);
}
fn probe11() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.time = 0.5;
    // А) камера высоко, смотрим вниз
    game.player.pos = math::V3::new(0.5, 90.0, 0.5);
    game.player.pitch = -1.1;
    let img = render_soft(&mut game, 320, 180);
    img.write_ppm(std::path::Path::new("look_down.ppm")).unwrap();
    println!("=== вид вниз ===");
    for (x, y) in [(160usize, 90usize), (160, 140), (80, 170)] {
        let i = y * 320 + x;
        println!(" px({x},{y}) {:?}", &img.px[i * 3..i * 3 + 3]);
    }
}
fn probe12() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.time = 0.5;
    game.player.pos = math::V3::new(0.5, 60.0, 0.5);
    game.player.pitch = -0.5;
    let img = render_soft(&mut game, 320, 180);
    // ASCII-карта по яркости: раньше брали номер тайла из карты пикселей,
    // но она убрана из растеризатора ради скорости.
    let ramp = b" .:-=+*#%@";
    for y in (0..180).step_by(4) {
        let mut line = String::new();
        for x in (0..320).step_by(4) {
            let i = (y * 320 + x) * 3;
            let l = (img.px[i] as u32 * 3 + img.px[i + 1] as u32 * 4 + img.px[i + 2] as u32 * 2) / 9;
            line.push(ramp[(l as usize * (ramp.len() - 1)) / 255] as char);
        }
        println!("{line}");
    }
}
fn probe13() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.time = 0.5;
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    println!("глаз={:?} напр={:?}", game.player.eye(), game.player.dir());
    let img = render_soft(&mut game, 320, 180);
    for (x,y) in [(160,120),(160,150),(160,175),(60,170),(280,170),(160,90)] {
        let i = y*320+x;
        println!("px({x:3},{y:3}) цвет={:?}", &img.px[i*3..i*3+3]);
    }
}
fn probe14() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.time = 0.5;
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    // Отключаем туман
    let mut img = render_soft(&mut game, 320, 180);
    img.write_ppm(std::path::Path::new("nofog.ppm")).unwrap();
    for (x, y) in [(160usize, 120usize), (160, 160), (60, 175)] {
        let i = y * 320 + x;
        println!("px({x},{y}) {:?}", &img.px[i * 3..i * 3 + 3]);
    }
}
fn probe15() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(320.0, 180.0);
    game.time = 0.5;
    game.player.pos = math::V3::new(0.5, 41.0, 0.5);
    game.player.pitch = -0.6;
    println!("высоты по лучу взгляда (yaw=0 → на север):");
    for z in [0,-4,-8,-12,-16,-20,-32,-48] {
        println!("  z={:4} height_at={:3}", z, game.world.height_at(0, z));
    }
    println!("column_top: (0,0)={} (0,-8)={} (0,-16)={}",
        game.world.column_top(0,0), game.world.column_top(0,-8), game.world.column_top(0,-16));
    // Рейкаст вниз-вперёд
    use rustcraft_core::player;
    if let Some(h) = player::raycast(&game.world, game.player.eye(), game.player.dir(), 60.0) {
        println!("луч попал в блок ({},{},{}) = {}", h.x, h.y, h.z, h.block);
    } else { println!("луч ни во что не попал"); }
    // Блоки под игроком
    let mut line = String::new();
    for y in (0..40).rev() {
        match game.world.get(0, y, 0) {
            0 => line.push('.'),
            16 => line.push('B'),
            3 => line.push('S'),
            2 => line.push('D'),
            1 => line.push('G'),
            13 => line.push('W'),
            _ => line.push('?'),
        }
    }
    println!("колонка (0,0) сверху вниз: {line}");
}
fn beauty() {
    let mut game = Game::new(2026);
    game.world.ensure_around(0.5, 0.5, 6);
    for _ in 0..80 { game.rebuild_dirty(); }
    game.set_size(1280.0, 720.0);
    // Ставим игрока на поверхность в центре и смотрим с горки
    let h = game.world.height_at(0, 0);
    println!("высота центра = {h}");
    game.player.pos = math::V3::new(0.5, h as f32 + 4.0, 0.5);
    game.player.pitch = -0.28;
    game.player.yaw = 0.7;
    game.time = 0.35;
    let img = render_soft(&mut game, 1280, 720);
    img.write_ppm(std::path::Path::new("beauty.ppm")).unwrap();
    println!("beauty.ppm готов");
}
/// Проверка камеры: точка прямо по направлению взгляда обязана оказаться
/// в центре кадра. Раньше эта команда использовалась при поиске «поворота
/// на 45°», теперь оставлена как регрессионный тест.
fn view_test() {
    let mut game = Game::new(1337);
    game.world.ensure_around(0.5, 0.5, 4);
    for _ in 0..40 { game.rebuild_dirty(); }
    game.set_size(960.0, 540.0);
    let mut bad = 0;
    for (yaw, pitch) in [
        (0.0f32, 0.0f32),
        (0.9, 0.0),
        (-0.9, 0.0),
        (1.5707964, 0.0),
        (0.0, 0.6),
        (0.0, -0.6),
        (0.7, 0.35),
        (2.4, -0.2),
    ] {
        game.player.yaw = yaw;
        game.player.pitch = pitch;
        let vp = game.view_proj();
        let e = game.player.eye();
        let d = game.player.dir();
        let p = [e.x + d.x * 5.0, e.y + d.y * 5.0, e.z + d.z * 5.0];
        let c = [
            vp[0] * p[0] + vp[4] * p[1] + vp[8] * p[2] + vp[12],
            vp[1] * p[0] + vp[5] * p[1] + vp[9] * p[2] + vp[13],
            vp[3] * p[0] + vp[7] * p[1] + vp[11] * p[2] + vp[15],
        ];
        let ndc = (c[0] / c[2], c[1] / c[2]);
        let ok = ndc.0.abs() < 1e-3 && ndc.1.abs() < 1e-3;
        if !ok { bad += 1; }
        println!("yaw {yaw:6.2} pitch {pitch:6.2} -> ndc ({:+.4},{:+.4}) {}", ndc.0, ndc.1, if ok { "ok" } else { "СМЕЩЕНО" });
    }
    // Правая рука: точка чуть правее оси взгляда должна уйти вправо по экрану,
    // и одинаково вверх и вниз — иначе картинка завалена вбок.
    game.player.yaw = 0.0;
    game.player.pitch = 0.0;
    let vp = game.view_proj();
    let e = game.player.eye();
    let mut ndc_x = 0.0;
    for dy in [-2.0f32, 0.0, 2.0] {
        let r = [e.x + 1.0, e.y + dy, e.z - 5.0];
        let c = [
            vp[0] * r[0] + vp[4] * r[1] + vp[8] * r[2] + vp[12],
            vp[1] * r[0] + vp[5] * r[1] + vp[9] * r[2] + vp[13],
            vp[3] * r[0] + vp[7] * r[1] + vp[11] * r[2] + vp[15],
        ];
        ndc_x = c[0] / c[2];
        println!("  точка (+1, {:+.0}, -5) -> ndc x {:+.4}", dy, ndc_x);
    }
    println!("сдвиг кадра вбок: {:.4} (0 — горизонт ровный)", ndc_x);

    // Движение: «вперёд» должно совпадать с направлением взгляда
    let mut g2 = Game::new(1337);
    g2.world.ensure_around(0.5, 0.5, 4);
    g2.player.pos = math::V3::new(0.5, 80.0, 0.5);
    g2.flying = true;
    g2.player.yaw = 0.0;
    let z0 = g2.player.pos.z;
    g2.joy = [0.0, 1.0];
    g2.update(0.1);
    println!("вперёд при yaw=0: dz={:+.2} (должно быть отрицательным — в сторону взгляда)", g2.player.pos.z - z0);
    println!("итог: смещённых ракурсов {bad}");
}

fn shot() {
    let mut game = Game::new(1337);
    // Прогреваем генерацию и меши
    game.world.ensure_around(game.player.pos.x, game.player.pos.z, 4);
    for _ in 0..40 {
        game.rebuild_dirty();
    }
    game.set_size(960.0, 540.0);
    game.player.pos.y += 6.0;
    game.player.pitch = -0.25;
    game.time = 0.3;
    let w = 960;
    let h = 540;
    println!("pos={:?} yaw={} pitch={}", game.player.pos, game.player.yaw, game.player.pitch);
    let bx = game.player.pos.x as i32;
    let bz = game.player.pos.z as i32;
    println!("height_at={} top={}", game.world.height_at(bx,bz), game.world.column_top(bx,bz));
    let mut meshed = 0; let mut tris = 0;
    for c in game.world.chunks.values() { if let Some(m)=&c.opaque_mesh { meshed+=1; tris += m.len()/24; } }
    println!("meshed={} tris={}", meshed, tris);
    if let Some(c) = game.world.chunks.values().next() {
        if let Some(m)=&c.opaque_mesh { println!("first verts {:?}", &m[..24.min(m.len())]); }
    }
    let img = render_soft(&mut game, w, h);
    let out = Path::new("shot.ppm");
    img.write_ppm(out).unwrap();
    println!("кадр записан: {} (чанков: {})", out.display(), game.world.chunks.len());
}

fn atlas() {
    let a = texgen::build_atlas();
    let mut out = format!("P6\n{} {}\n255\n", texgen::ATLAS, texgen::ATLAS).into_bytes();
    for i in 0..(texgen::ATLAS * texgen::ATLAS) {
        out.push(a[i * 4]);
        out.push(a[i * 4 + 1]);
        out.push(a[i * 4 + 2]);
    }
    std::fs::write("atlas.ppm", out).unwrap();
    println!("атлас записан: atlas.ppm");
}























