//! Автоподбор: перебирает варианты шейдера и ищет тот, что совпадает с CPU.
//!
//! Запуск: `set RUSTCRAFT_AUTOTUNE=1 && rustcraft.exe`.
//!
//! Зачем это нужно. Основной шейдер (`terrain_shader.rs`) собран вручную и
//! пока расходится с эталоном на процессоре — расхождение внутри `value_noise`.
//! Вместо ручной бисекции этот модуль сам собирает варианты расчёта, гоняет
//! каждый через видеокарту и печатает таблицу совпадений. Побеждает вариант
//! с наибольшим числом совпавших колонок.
//!
//! Устройство и очередь здесь создаются заново, чтобы модуль не зависел от
//! того, как инициализируется игра: нужен только вычислительный конвейер.

#![allow(dead_code)]

use std::ffi::c_void;
use std::ptr;

use crate::terrain_gpu::{self, TerrainGpu};
use crate::vk::{self, *};

/// Бит «очередь умеет вычисления» (`VK_QUEUE_COMPUTE_BIT`).
const QUEUE_COMPUTE: u32 = 0x0000_0002;

/// Сколько колонок сверяем. Ровно один вызов шейдера.
const COLS: usize = 1024;

/// Точки для сверки: сетка 32×32 с шагом 7 от -64.
///
/// Тот же набор, что в `terrain_gpu::self_test`, чтобы результаты были
/// сравнимы с прежними прогонами.
fn probe_columns() -> Vec<(i32, i32)> {
    let mut columns = Vec::with_capacity(COLS);
    for z in 0..32 {
        for x in 0..32 {
            columns.push((x * 7 - 64, z * 7 - 64));
        }
    }
    columns
}

/// Прогнать один вариант шейдера и сравнить с эталоном.
///
/// Возвращает `(совпало высот, совпало масок, первая плохая колонка)`.
fn run_variant(
    v: &Vk,
    device: VkDevice,
    physical: VkPhysicalDevice,
    queue: VkQueue,
    pool: VkCommandPool,
    bytes: &[u8],
    seed: u32,
    columns: &[(i32, i32)],
    cpu: &(Vec<i32>, Vec<[u32; 8]>),
) -> Result<(usize, usize, i32), String> {
    let mut gpu = match unsafe { TerrainGpu::new(device, physical, queue, pool, bytes) } {
        Some(g) => g,
        None => return Err("конвейер не собрался".to_string()),
    };
    let res = unsafe { gpu.run(device, seed, columns) };
    unsafe { gpu.destroy(device) };
    let (gh, gm) = match res {
        Some(r) => r,
        None => return Err("запуск не удался".to_string()),
    };
    let mut h_ok = 0;
    let mut m_ok = 0;
    let mut first_bad = -1;
    for i in 0..columns.len() {
        if gh[i] == cpu.0[i] {
            h_ok += 1;
        } else if first_bad < 0 {
            first_bad = i as i32;
        }
        if gm[i] == cpu.1[i] {
            m_ok += 1;
        }
    }
    Ok((h_ok, m_ok, first_bad))
}

/// Главная функция автоподбора.
pub fn autotune() {
    let v = match vk::lib() {
        Some(v) => v,
        None => {
            println!("Vulkan не загрузился — подбирать нечего.");
            return;
        }
    };

    // ---------- Экземпляр ----------
    let app_info = ApplicationInfo {
        s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
        p_next: ptr::null(),
        p_application_name: b"rustcraft-autotune\0".as_ptr(),
        application_version: 1,
        p_engine_name: b"rustcraft\0".as_ptr(),
        engine_version: 1,
        api_version: (1 << 22) | (1 << 12), // Vulkan 1.1
    };
    let ici = InstanceCreateInfo {
        s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        p_application_info: &app_info,
        enabled_layer_count: 0,
        pp_enabled_layer_names: ptr::null(),
        enabled_extension_count: 0,
        pp_enabled_extension_names: ptr::null(),
    };
    let mut instance = VkInstance::NULL;
    let r = unsafe {
        (v.vkCreateInstance)(&ici as *const _ as *const c_void, ptr::null(), &mut instance)
    };
    if r != VK_SUCCESS {
        println!("vkCreateInstance: код {r}");
        return;
    }

    // ---------- Видеокарта ----------
    let mut count = 0u32;
    unsafe { (v.vkEnumeratePhysicalDevices)(instance, &mut count, ptr::null_mut()) };
    if count == 0 {
        println!("видеокарт с Vulkan нет");
        unsafe { (v.vkDestroyInstance)(instance, ptr::null()) };
        return;
    }
    let mut devices = vec![VkPhysicalDevice::NULL; count as usize];
    unsafe { (v.vkEnumeratePhysicalDevices)(instance, &mut count, devices.as_mut_ptr()) };
    let physical = devices[0];

    let mut props: PhysicalDeviceProperties = unsafe { std::mem::zeroed() };
    unsafe {
        (v.vkGetPhysicalDeviceProperties)(physical, &mut props as *mut _ as *mut c_void);
    }
    let name = unsafe { std::ffi::CStr::from_ptr(props.device_name.as_ptr() as *const i8) }
        .to_string_lossy()
        .to_string();
    println!("видеокарта: {name}");

    // ---------- Очередь с вычислениями ----------
    let mut fam_count = 0u32;
    unsafe {
        (v.vkGetPhysicalDeviceQueueFamilyProperties)(physical, &mut fam_count, ptr::null_mut());
    }
    let mut fams: Vec<QueueFamilyProperties> =
        vec![unsafe { std::mem::zeroed() }; fam_count as usize];
    unsafe {
        (v.vkGetPhysicalDeviceQueueFamilyProperties)(
            physical,
            &mut fam_count,
            fams.as_mut_ptr() as *mut c_void,
        );
    }
    let fam = match fams
        .iter()
        .position(|q| q.queue_flags & QUEUE_COMPUTE != 0)
    {
        Some(f) => f as u32,
        None => {
            println!("нет очереди с поддержкой вычислений");
            unsafe { (v.vkDestroyInstance)(instance, ptr::null()) };
            return;
        }
    };

    // ---------- Устройство ----------
    let prio = 1.0f32;
    let qinfo = DeviceQueueCreateInfo {
        s_type: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        queue_family_index: fam,
        queue_count: 1,
        p_queue_priorities: &prio,
    };
    let dci = DeviceCreateInfo {
        s_type: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        queue_create_info_count: 1,
        p_queue_create_infos: &qinfo,
        enabled_layer_count: 0,
        pp_enabled_layer_names: ptr::null(),
        enabled_extension_count: 0,
        pp_enabled_extension_names: ptr::null(),
        p_enabled_features: ptr::null(),
    };
    let mut device = VkDevice::NULL;
    let r = unsafe {
        (v.vkCreateDevice)(physical, &dci as *const _ as *const c_void, ptr::null(), &mut device)
    };
    if r != VK_SUCCESS {
        println!("vkCreateDevice: код {r}");
        unsafe { (v.vkDestroyInstance)(instance, ptr::null()) };
        return;
    }
    let mut queue = VkQueue::NULL;
    unsafe { (v.vkGetDeviceQueue)(device, fam, 0, &mut queue) };

    let mut cpi: CommandPoolCreateInfo = unsafe { std::mem::zeroed() };
    cpi.s_type = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO;
    cpi.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
    cpi.queue_family_index = fam;
    let mut pool = VkCommandPool::NULL;
    if unsafe {
        (v.vkCreateCommandPool)(device, &cpi as *const _ as *const c_void, ptr::null(), &mut pool)
    } != VK_SUCCESS
    {
        println!("vkCreateCommandPool не удался");
        unsafe {
            (v.vkDestroyDevice)(device, ptr::null());
            (v.vkDestroyInstance)(instance, ptr::null());
        }
        return;
    }

    // ---------- Эталон на процессоре ----------
    let seed = 20240601u32;
    let columns = probe_columns();
    let cpu = terrain_gpu::compute_cpu(seed, &columns);

    // ---------- Перебор ----------
    let mut list: Vec<(&'static str, Vec<u8>)> = Vec::new();
    list.push(("текущий", crate::terrain_shader::build().bytes));
    for (name, bytes) in crate::terrain_shader::build_variants() {
        list.push((name, bytes));
    }

    println!("вариантов: {}", list.len());
    println!();
    println!("{:<30} {:>12} {:>12} {:>8}", "вариант", "высоты", "маски", "первый");
    println!("{}", "-".repeat(66));

    let mut best: Option<(usize, usize, &'static str)> = None;
    for (name, bytes) in &list {
        match run_variant(&v, device, physical, queue, pool, bytes, seed, &columns, &cpu) {
            Ok((h_ok, m_ok, first_bad)) => {
                println!(
                    "{:<30} {:>5}/{:<6} {:>5}/{:<6} {:>8}",
                    name,
                    h_ok,
                    columns.len(),
                    m_ok,
                    columns.len(),
                    first_bad
                );
                let better = match best {
                    None => true,
                    Some((bh, bm, _)) => (h_ok, m_ok) > (bh, bm),
                };
                if better {
                    best = Some((h_ok, m_ok, name));
                }
            }
            Err(e) => println!("{:<30} {}", name, e),
        }
    }

    println!();
    match best {
        Some((h, m, name)) if h == columns.len() && m == columns.len() => {
            println!(
                "ЛУЧШИЙ: {name} — полное совпадение ({h}/{}, {m}/{})",
                columns.len(),
                columns.len()
            );
        }
        Some((h, m, name)) => println!(
            "ЛУЧШИЙ: {name} — высоты {h}/{}, маски {m}/{}",
            columns.len(),
            columns.len()
        ),
        None => println!("ни один вариант не отработал"),
    }

    unsafe {
        (v.vkDestroyCommandPool)(device, pool, ptr::null());
        (v.vkDestroyDevice)(device, ptr::null());
        (v.vkDestroyInstance)(instance, ptr::null());
    }
}
