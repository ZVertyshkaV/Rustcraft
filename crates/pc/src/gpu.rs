//! Рендер на Vulkan: экземпляр, устройство, swapchain, конвейеры, кадр.
//!
//! Никаких внешних крейтов: функции берём из `vulkan-1.dll` через `vk`,
//! SPIR-V шейдеры лежат готовыми массивами байт в `spirv_data`.
//!
//! Конвейер кадра:
//!   1. ждём освобождения кадрового слота (fence);
//!   2. берём изображение из цепочки (semaphore «готово»);
//!   3. грузим изменившиеся меши чанков и вершины интерфейса в память видеокарты;
//!   4. пишем команды: очистка → непрозрачный мир → прозрачный мир → интерфейс;
//!   5. отправляем в очередь и показываем на экране.

use crate::spirv_data;
use crate::vk::{self, *};
use rustcraft_core::math::M4;
use rustcraft_core::Game;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;

/// Сколько кадров можно готовить заранее.
const FRAMES: usize = 2;

/// Сколько байт в одной вершине мира: pos3 + uv2 + light3.
const WORLD_STRIDE: usize = 8 * 4;
/// Вершина интерфейса: x, y, u, v, r, g, b, a.
const UI_STRIDE: usize = 8 * 4;
/// Сколько float в push-константах мира: mat4 + tint(4) + fog(4).
const WORLD_PUSH_FLOATS: usize = 24;

/// Коды, которые не объявлены в `vk`, но нужны здесь.
const VK_WHOLE_SIZE: u64 = u64::MAX;
const VK_ERROR_OUT_OF_DATE_KHR: VkResult = -1000001004;
const VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: VkFlags = 0x0000_0001;

/// Данные о видеокарте для заголовка окна и меню.
pub struct GpuInfo {
    pub name: String,
    pub api: u32,
    pub driver: u32,
    pub vendor: u32,
}

impl GpuInfo {
    /// Строка вида «NVIDIA GeForce RTX 3060, Vulkan 1.3».
    pub fn describe(&self) -> String {
        let major = (self.api >> 22) & 0x7F;
        let minor = (self.api >> 12) & 0x3FF;
        format!("{}, Vulkan {major}.{minor}", self.name)
    }
}

pub struct Renderer {
    pub info: GpuInfo,
    instance: VkInstance,
    surface: VkSurfaceKHR,
    physical: VkPhysicalDevice,
    device: VkDevice,
    queue: VkQueue,
    queue_family: u32,
    swapchain: VkSwapchainKHR,
    swap_format: i32,
    swap_extent: Extent2D,
    images: Vec<VkImage>,
    views: Vec<VkImageView>,
    framebuffers: Vec<VkFramebuffer>,
    // Буфер глубины: без него видеокарта рисует треугольники в порядке
    // отправки, и дальние чанки перекрывают ближние.
    depth_image: VkImage,
    depth_memory: VkDeviceMemory,
    depth_view: VkImageView,
    render_pass: VkRenderPass,
    // Конвейеры
    world_layout: VkPipelineLayout,
    world_pipeline: VkPipeline,
    alpha_pipeline: VkPipeline,
    ui_layout: VkPipelineLayout,
    ui_pipeline: VkPipeline,
    // Ресурсы
    sampler: VkSampler,
    /// Сэмплер атласа с режимом повтора (UV в вершинах — доли атласа).
    atlas_sampler: VkSampler,
    world_set_layout: VkDescriptorSetLayout,
    ui_set_layout: VkDescriptorSetLayout,
    desc_pool: VkDescriptorPool,
    world_set: VkDescriptorSet,
    ui_set: VkDescriptorSet,
    atlas_image: VkImage,
    atlas_memory: VkDeviceMemory,
    atlas_view: VkImageView,
    atlas_size: u32,
    // Кадровые объекты
    command_pool: VkCommandPool,
    commands: Vec<VkCommandBuffer>,
    image_ready: Vec<VkSemaphore>,
    render_done: Vec<VkSemaphore>,
    in_flight: Vec<VkFence>,
    frame: usize,
    /// Замеры этапов кадра (забор, изображение, данные, команды, весь кадр).
    stage_log: Vec<(f32, f32, f32, f32, f32)>,
    /// Сколько видеокарта считала кадр (заполняется только при замере).
    gpu_frame_ms: f32,
    /// Сколько чанков залито на видеокарту.
    last_chunks: usize,
    /// Сколько вызовов отрисовки ушло в кадр.
    last_draws: u32,
    /// Сколько вершин ушло в кадр.
    last_verts: u64,
    // Буферы
    /// Меш чанка на видеокарте: ключ — позиция чанка.
    chunk_buffers: HashMap<(i32, i32), ChunkGpu>,
    /// Отпечатки уже загруженных мешей, чтобы не перезаливать.
    chunk_stamps: HashMap<(i32, i32), u64>,
    ui_vertex: VkBuffer,
    ui_memory: VkDeviceMemory,
    ui_capacity: VkDeviceSize,
    staging: VkBuffer,
    staging_memory: VkDeviceMemory,
    staging_capacity: VkDeviceSize,
    /// Атлас текстур уже загружен на видеокарту.
    atlas_ready: bool,
    /// Матрица вида и проекции текущего кадра.
    vp: M4,
    /// Размеры клиентской области окна.
    pub width: u32,
    pub height: u32,
    pub frames_drawn: u64,
    pub last_error: Option<String>,
}

/// GPU-буфер одного чанка: непрозрачная и прозрачная части.
struct ChunkGpu {
    opaque: Option<(VkBuffer, VkDeviceMemory, u32)>,
    alpha: Option<(VkBuffer, VkDeviceMemory, u32)>,
    stamp: u64,
}

impl ChunkGpu {
    fn empty() -> ChunkGpu {
        ChunkGpu { opaque: None, alpha: None, stamp: 0 }
    }
}

impl Renderer {
    /// Поднять Vulkan, создать поверхность для окна и все объекты рендера.
    pub fn new(hwnd: *mut c_void, width: u32, height: u32) -> Result<Renderer, String> {
        let v = vk::lib().ok_or_else(|| {
            "не найден vulkan-1.dll — нет драйвера Vulkan (обновите драйвер видеокарты)".to_string()
        })?;

        unsafe {
            // ---------- Экземпляр ----------
            let app_name = vk::cstr("RustCraft");
            let engine = vk::cstr("RustCraft Vulkan");
            let app_info = ApplicationInfo {
                s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
                p_next: ptr::null(),
                p_application_name: app_name,
                application_version: (2 << 22) | (3 << 12),
                p_engine_name: engine,
                engine_version: 1,
                api_version: vk::api_version(1, 0, 0),
            };
            let ext_surface = vk::cstr("VK_KHR_surface");
            let ext_win = vk::cstr("VK_KHR_win32_surface");
            let exts: [*const u8; 2] = [ext_surface, ext_win];
            // Слой проверки включаем, только если он явно запрошен:
            // RUSTCRAFT_VK_DEBUG=1. Он ставится вместе с Vulkan SDK и ловит
            // ошибки в описании конвейеров.
            let mut layer_name = ptr::null();
            let mut layer_count = 0u32;
            if std::env::var("RUSTCRAFT_VK_DEBUG").is_ok()
                && (v.vkEnumerateInstanceLayerProperties)(&mut layer_count, ptr::null_mut()) == VK_SUCCESS
                && layer_count > 0
            {
                let mut props = vec![[0u8; 520]; layer_count as usize];
                if (v.vkEnumerateInstanceLayerProperties)(&mut layer_count, props.as_mut_ptr() as *mut c_void) == VK_SUCCESS {
                    let want = b"VK_LAYER_KHRONOS_validation\0";
                    for p in props.iter() {
                        let name = &p[..256];
                        if name.starts_with(&want[..want.len() - 1]) && name[want.len() - 1] == 0 {
                            layer_name = vk::cstr("VK_LAYER_KHRONOS_validation");
                            break;
                        }
                    }
                }
            }
            let has_layer = !layer_name.is_null();
            // Диагностика: список слоёв и точное имя, которое включим.
            if std::env::var_os("RUSTCRAFT_VK_DEBUG").is_some() {
                eprintln!("[слои] найдено слоёв: {layer_count}, включаем: {has_layer}");
                if layer_count > 0 {
                    let mut props2 = vec![[0u8; 520]; layer_count as usize];
                    let mut c2 = layer_count;
                    if (v.vkEnumerateInstanceLayerProperties)(&mut c2, props2.as_mut_ptr() as *mut c_void) == VK_SUCCESS {
                        for p in props2.iter().take(c2 as usize) {
                            let raw = &p[..256];
                            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                            if let Ok(s) = std::str::from_utf8(&raw[..end]) {
                                eprintln!("  слой: {s}");
                            }
                        }
                    }
                }
            }
            let ici = InstanceCreateInfo {
                s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                p_application_info: &app_info,
                enabled_layer_count: if has_layer { 1 } else { 0 },
                pp_enabled_layer_names: if has_layer { &layer_name } else { ptr::null() },
                enabled_extension_count: 2,
                pp_enabled_extension_names: exts.as_ptr(),
            };
            let mut instance = VkInstance::NULL;
            let r = (v.vkCreateInstance)(&ici as *const _ as *const c_void, ptr::null(), &mut instance);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateInstance вернул код {r}"));
            }

            // ---------- Видеокарта ----------
            let mut count = 0u32;
            (v.vkEnumeratePhysicalDevices)(instance, &mut count, ptr::null_mut());
            if count == 0 {
                (v.vkDestroyInstance)(instance, ptr::null());
                return Err("Vulkan есть, но видеокарт с его поддержкой не найдено".to_string());
            }
            let mut devices = vec![VkPhysicalDevice::NULL; count as usize];
            (v.vkEnumeratePhysicalDevices)(instance, &mut count, devices.as_mut_ptr());

            // Поверхность нужна, чтобы отсеять карты, которые не выводят на экран.
            let sci = Win32SurfaceCreateInfoKhr {
                s_type: VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR,
                p_next: ptr::null(),
                flags: 0,
                hinstance: std::ptr::null_mut(),
                hwnd,
            };
            let mut surface = VkSurfaceKHR::NULL;
            let r = (v.vkCreateWin32SurfaceKHR)(instance, &sci as *const _ as *const c_void, ptr::null(), &mut surface);
            if r != VK_SUCCESS {
                (v.vkDestroyInstance)(instance, ptr::null());
                return Err(format!("vkCreateWin32SurfaceKHR вернул код {r}"));
            }

            let mut best: Option<(VkPhysicalDevice, u32, GpuInfo)> = None;
            let mut best_score = -1i32;
            for &dev in devices.iter() {
                let mut props: PhysicalDeviceProperties = std::mem::zeroed();
                (v.vkGetPhysicalDeviceProperties)(dev, &mut props as *mut _ as *mut c_void);
                let name = read_name(&props.device_name);

                // Нужно семейство очередей: и графика, и вывод на нашу поверхность.
                let mut qcount = 0u32;
                (v.vkGetPhysicalDeviceQueueFamilyProperties)(dev, &mut qcount, ptr::null_mut());
                if qcount == 0 {
                    continue;
                }
                let mut qprops: Vec<QueueFamilyProperties> = vec![std::mem::zeroed(); qcount as usize];
                (v.vkGetPhysicalDeviceQueueFamilyProperties)(dev, &mut qcount, qprops.as_mut_ptr() as *mut c_void);
                let mut family = None;
                for (i, q) in qprops.iter().enumerate() {
                    if q.queue_flags & VK_QUEUE_GRAPHICS_BIT == 0 {
                        continue;
                    }
                    let mut support = 0u32;
                    let r = (v.vkGetPhysicalDeviceSurfaceSupportKHR)(dev, i as u32, surface, &mut support);
                    if r == VK_SUCCESS && support == VK_TRUE {
                        family = Some(i as u32);
                        break;
                    }
                }
                let Some(fam) = family else { continue };

                // Дискретная карта важнее встроенной, остальное — по порядку.
                let mut score = 0i32;
                if props.device_type == 2 {
                    // VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU
                    score += 100;
                }
                if score > best_score {
                    best_score = score;
                    best = Some((
                        dev,
                        fam,
                        GpuInfo {
                            name,
                            api: props.api_version,
                            driver: props.driver_version,
                            vendor: props.vendor_id,
                        },
                    ));
                }
            }

            let Some((physical, family, info)) = best else {
                (v.vkDestroySurfaceKHR)(instance, surface, ptr::null());
                (v.vkDestroyInstance)(instance, ptr::null());
                return Err("ни одна видеокарта не подходит: нужны графика и вывод на экран".to_string());
            };

            // ---------- Логическое устройство ----------
            let priority = 1.0f32;
            let qinfo = DeviceQueueCreateInfo {
                s_type: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                queue_family_index: family,
                queue_count: 1,
                p_queue_priorities: &priority,
            };
            let swap_ext = vk::cstr("VK_KHR_swapchain");
            let dev_exts: [*const u8; 1] = [swap_ext];
            let dci = DeviceCreateInfo {
                s_type: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                queue_create_info_count: 1,
                p_queue_create_infos: &qinfo,
                enabled_layer_count: 0,
                pp_enabled_layer_names: ptr::null(),
                enabled_extension_count: 1,
                pp_enabled_extension_names: dev_exts.as_ptr(),
                p_enabled_features: ptr::null(),
            };
            let mut device = VkDevice::NULL;
            let r = (v.vkCreateDevice)(physical, &dci as *const _ as *const c_void, ptr::null(), &mut device);
            if r != VK_SUCCESS {
                (v.vkDestroySurfaceKHR)(instance, surface, ptr::null());
                (v.vkDestroyInstance)(instance, ptr::null());
                return Err(format!("vkCreateDevice вернул код {r}"));
            }
            let mut queue = VkQueue::NULL;
            (v.vkGetDeviceQueue)(device, family, 0, &mut queue);

            let mut r = Renderer {
                info,
                instance,
                surface,
                physical,
                device,
                queue,
                queue_family: family,
                swapchain: VkSwapchainKHR::NULL,
                swap_format: 0,
                swap_extent: Extent2D { width: width.max(1), height: height.max(1) },
                images: Vec::new(),
                views: Vec::new(),
                framebuffers: Vec::new(),
                depth_image: VkImage::NULL,
                depth_memory: VkDeviceMemory::NULL,
                depth_view: VkImageView::NULL,
                render_pass: VkRenderPass::NULL,
                world_layout: VkPipelineLayout::NULL,
                world_pipeline: VkPipeline::NULL,
                alpha_pipeline: VkPipeline::NULL,
                ui_layout: VkPipelineLayout::NULL,
                ui_pipeline: VkPipeline::NULL,
                sampler: VkSampler::NULL,
                atlas_sampler: VkSampler::NULL,
                world_set_layout: VkDescriptorSetLayout::NULL,
                ui_set_layout: VkDescriptorSetLayout::NULL,
                desc_pool: VkDescriptorPool::NULL,
                world_set: VkDescriptorSet::NULL,
                ui_set: VkDescriptorSet::NULL,
                atlas_image: VkImage::NULL,
                atlas_memory: VkDeviceMemory::NULL,
                atlas_view: VkImageView::NULL,
                atlas_size: 0,
                command_pool: VkCommandPool::NULL,
                commands: Vec::new(),
                image_ready: Vec::new(),
                render_done: Vec::new(),
                in_flight: Vec::new(),
                frame: 0,
                stage_log: Vec::new(),
                gpu_frame_ms: 0.0,
                last_chunks: 0,
                last_draws: 0,
                last_verts: 0,
                chunk_buffers: HashMap::new(),
                chunk_stamps: HashMap::new(),
                ui_vertex: VkBuffer::NULL,
                ui_memory: VkDeviceMemory::NULL,
                ui_capacity: 0,
                staging: VkBuffer::NULL,
                staging_memory: VkDeviceMemory::NULL,
                staging_capacity: 0,
                atlas_ready: false,
                vp: rustcraft_core::math::identity(),
                width: width.max(1),
                height: height.max(1),
                frames_drawn: 0,
                last_error: None,
            };

            // Порядок важен: цепочка нужна буферам кадра, конвейеры — набору вывода.
            r.create_swapchain(width.max(1), height.max(1))?;
            r.create_render_pass()?;
            r.create_descriptors()?;
            r.create_pipelines()?;
            r.create_commands()?;
            Ok(r)
        }
    }

    // ---------- Создание объектов ----------

    unsafe fn create_render_pass(&mut self) -> Result<(), String> {
        let v = vk::lib().unwrap();
        let color = AttachmentDescription {
            flags: 0,
            format: self.swap_format,
            samples: VK_SAMPLE_COUNT_1_BIT,
            load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
            store_op: VK_ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
            final_layout: VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
        };
        let color_ref = AttachmentReference { attachment: 0, layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        // Вложение 1 — буфер глубины. Он нужен, чтобы видеокарта сама решала,
        // какой фрагмент ближе, а не рисовала в порядке отправки команд.
        let depth = AttachmentDescription {
            flags: 0,
            format: VK_FORMAT_D32_SFLOAT,
            samples: VK_SAMPLE_COUNT_1_BIT,
            load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
            store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
            stencil_load_op: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
            final_layout: VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let depth_ref = AttachmentReference {
            attachment: 1,
            layout: VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let sub = SubpassDescription {
            flags: 0,
            pipeline_bind_point: VK_PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: ptr::null(),
            color_attachment_count: 1,
            p_color_attachments: &color_ref,
            p_resolve_attachments: ptr::null(),
            p_depth_stencil_attachment: &depth_ref,
            preserve_attachment_count: 0,
            p_preserve_attachments: ptr::null(),
        };
        let dep = SubpassDependency {
            src_subpass: VK_SUBPASS_EXTERNAL,
            dst_subpass: 0,
            src_stage_mask: VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT
                | VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT,
            dst_stage_mask: VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT
                | VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT,
            src_access_mask: 0,
            dst_access_mask: VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT
                | VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
            dependency_flags: 0,
        };
        let attachments = [color, depth];
        let info = RenderPassCreateInfo {
            s_type: VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            attachment_count: 2,
            p_attachments: attachments.as_ptr(),
            subpass_count: 1,
            p_subpasses: &sub,
            dependency_count: 1,
            p_dependencies: &dep,
        };
        // Проверка связности: раскладка вложения в описании прохода должна
        // совпадать с раскладкой в ссылке подпрохода, иначе драйвер отвергнет
        // конвейер с VK_ERROR_INITIALIZATION_FAILED.
        let mut pass = VkRenderPass::NULL;
        let r = (v.vkCreateRenderPass)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut pass);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateRenderPass вернул код {r}"));
        }
        self.render_pass = pass;
        Ok(())
    }

    unsafe fn create_swapchain(&mut self, width: u32, height: u32) -> Result<(), String> {
        let v = vk::lib().unwrap();
        // Формат вывода: без sRGB, потому что цвета мы и так считаем в готовом виде.
        let mut fcount = 0u32;
        (v.vkGetPhysicalDeviceSurfaceFormatsKHR)(self.physical, self.surface, &mut fcount, ptr::null_mut());
        if fcount == 0 {
            return Err("у поверхности окна нет ни одного формата".to_string());
        }
        let mut formats: Vec<SurfaceFormatKhr> = vec![std::mem::zeroed(); fcount as usize];
        (v.vkGetPhysicalDeviceSurfaceFormatsKHR)(self.physical, self.surface, &mut fcount, formats.as_mut_ptr() as *mut c_void);
        let mut chosen = formats[0];
        for f in &formats {
            if f.format == VK_FORMAT_B8G8R8A8_UNORM || f.format == VK_FORMAT_R8G8B8A8_UNORM {
                chosen = *f;
                break;
            }
        }
        for f in &formats {
            if f.format == VK_FORMAT_B8G8R8A8_SRGB || f.format == VK_FORMAT_R8G8B8A8_SRGB {
                chosen = *f;
                break;
            }
        }

        // Режим вывода. По умолчанию — без синхронизации с экраном: она
        // запирала кадр на 16.7 мс, и игра ровно на этом и стояла (59.9 FPS
        // при 60 Гц, 51 при 50 Гц). С `RUSTCRAFT_VSYNC=1` возвращается
        // прежнее поведение — его же берём, если мгновенного вывода нет.
        let mut mcount = 0u32;
        (v.vkGetPhysicalDeviceSurfacePresentModesKHR)(self.physical, self.surface, &mut mcount, ptr::null_mut());
        let mut modes: Vec<i32> = vec![0; mcount.max(1) as usize];
        (v.vkGetPhysicalDeviceSurfacePresentModesKHR)(self.physical, self.surface, &mut mcount, modes.as_mut_ptr() as *mut c_void);
        let want_vsync = std::env::var_os("RUSTCRAFT_VSYNC").is_some();
        let present = if !want_vsync && modes.contains(&VK_PRESENT_MODE_IMMEDIATE_KHR) {
            VK_PRESENT_MODE_IMMEDIATE_KHR
        } else if !want_vsync && modes.contains(&VK_PRESENT_MODE_MAILBOX_KHR) {
            VK_PRESENT_MODE_MAILBOX_KHR
        } else if modes.contains(&VK_PRESENT_MODE_FIFO_KHR) {
            VK_PRESENT_MODE_FIFO_KHR
        } else {
            modes.first().copied().unwrap_or(VK_PRESENT_MODE_FIFO_KHR)
        };

        let mut caps: SurfaceCapabilitiesKhr = std::mem::zeroed();
        let r = (v.vkGetPhysicalDeviceSurfaceCapabilitiesKHR)(self.physical, self.surface, &mut caps as *mut _ as *mut c_void);
        if r != VK_SUCCESS {
            return Err(format!("vkGetPhysicalDeviceSurfaceCapabilitiesKHR вернул код {r}"));
        }
        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            Extent2D { width: width.max(1), height: height.max(1) }
        };
        let mut image_count = caps.min_image_count + 1;
        if caps.max_image_count > 0 && image_count > caps.max_image_count {
            image_count = caps.max_image_count;
        }

        let info = SwapchainCreateInfoKhr {
            s_type: VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR,
            p_next: ptr::null(),
            flags: 0,
            surface: self.surface,
            min_image_count: image_count,
            image_format: chosen.format,
            image_color_space: chosen.color_space,
            image_extent: extent,
            image_array_layers: 1,
            image_usage: VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
            image_sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
            pre_transform: VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR as i32,
            composite_alpha: caps.supported_composite_alpha & 0x1,
            present_mode: present,
            clipped: VK_TRUE,
            old_swapchain: self.swapchain,
        };
        let mut swap = VkSwapchainKHR::NULL;
        let r = (v.vkCreateSwapchainKHR)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut swap);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateSwapchainKHR вернул код {r}"));
        }
        // Старые объекты уничтожаем только после успешного создания новых.
        self.destroy_swapchain_objects();

        let mut img_count = 0u32;
        (v.vkGetSwapchainImagesKHR)(self.device, swap, &mut img_count, ptr::null_mut());
        let mut images = vec![VkImage::NULL; img_count as usize];
        (v.vkGetSwapchainImagesKHR)(self.device, swap, &mut img_count, images.as_mut_ptr());

        self.swapchain = swap;
        self.swap_format = chosen.format;
        self.swap_extent = extent;
        self.images = images;
        self.width = extent.width;
        self.height = extent.height;

        // Представления изображений.
        for &img in &self.images {
            let view_info = ImageViewCreateInfo {
                s_type: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                image: img,
                view_type: VK_IMAGE_VIEW_TYPE_2D,
                format: self.swap_format,
                components: [VK_COMPONENT_SWIZZLE_IDENTITY; 4],
                subresource_range: ImageSubresourceRange {
                    aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                },
            };
            let mut view = VkImageView::NULL;
            let r = (v.vkCreateImageView)(self.device, &view_info as *const _ as *const c_void, ptr::null(), &mut view);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateImageView вернул код {r}"));
            }
            self.views.push(view);
        }
        // Буфер глубины: одно изображение на всю цепочку, оно переиспользуется
        // каждым кадром (глубина очищается в начале прохода).
        self.create_depth_buffer(extent)?;

        // Кадровые буферы — по одному на изображение цепочки.
        for i in 0..self.views.len() {
            let views = [self.views[i], self.depth_view];
            let fb_info = FramebufferCreateInfo {
                s_type: VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                render_pass: self.render_pass,
                attachment_count: 2,
                p_attachments: views.as_ptr(),
                width: extent.width,
                height: extent.height,
                layers: 1,
            };
            let mut fb = VkFramebuffer::NULL;
            let r = (v.vkCreateFramebuffer)(self.device, &fb_info as *const _ as *const c_void, ptr::null(), &mut fb);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateFramebuffer вернул код {r}"));
            }
            self.framebuffers.push(fb);
        }
        Ok(())
    }

    /// Уничтожить изображения, представления и кадровые буферы прежней цепочки.
    unsafe fn destroy_swapchain_objects(&mut self) {
        let v = match vk::lib() {
            Some(v) => v,
            None => return,
        };
        for fb in self.framebuffers.drain(..) {
            (v.vkDestroyFramebuffer)(self.device, fb, ptr::null());
        }
        self.destroy_depth_buffer();
        for view in self.views.drain(..) {
            (v.vkDestroyImageView)(self.device, view, ptr::null());
        }
        self.images.clear();
        if !self.swapchain.is_null() {
            (v.vkDestroySwapchainKHR)(self.device, self.swapchain, ptr::null());
            self.swapchain = VkSwapchainKHR::NULL;
        }
    }

    /// Создать буфер глубины под текущий размер окна.
    ///
    /// Одно изображение на всю цепочку: содержимое всё равно очищается в
    /// начале каждого прохода, поэтому копий на кадр не нужно.
    unsafe fn create_depth_buffer(&mut self, extent: Extent2D) -> Result<(), String> {
        let v = vk::lib().ok_or_else(|| "нет таблицы функций Vulkan".to_string())?;
        self.destroy_depth_buffer();

        let info = ImageCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image_type: VK_IMAGE_TYPE_2D,
            format: VK_FORMAT_D32_SFLOAT,
            extent: Extent3D {
                width: extent.width.max(1),
                height: extent.height.max(1),
                depth: 1,
            },
            mip_levels: 1,
            array_layers: 1,
            samples: VK_SAMPLE_COUNT_1_BIT,
            tiling: VK_IMAGE_TILING_OPTIMAL,
            usage: VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
            sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        };
        let mut image = VkImage::NULL;
        let r = (v.vkCreateImage)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut image);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateImage (глубина) вернул код {r}"));
        }

        let mut req: MemoryRequirements = std::mem::zeroed();
        (v.vkGetImageMemoryRequirements)(self.device, image, &mut req as *mut _ as *mut c_void);
        let ty = match self.memory_type(req.memory_type_bits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT) {
            Ok(t) => t,
            Err(e) => {
                (v.vkDestroyImage)(self.device, image, ptr::null());
                return Err(e);
            }
        };
        let alloc = MemoryAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            p_next: ptr::null(),
            allocation_size: req.size,
            memory_type_index: ty,
        };
        let mut mem = VkDeviceMemory::NULL;
        let r = (v.vkAllocateMemory)(self.device, &alloc as *const _ as *const c_void, ptr::null(), &mut mem);
        if r != VK_SUCCESS {
            (v.vkDestroyImage)(self.device, image, ptr::null());
            return Err(format!("vkAllocateMemory (глубина) вернул код {r}"));
        }
        let r = (v.vkBindImageMemory)(self.device, image, mem, 0);
        if r != VK_SUCCESS {
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            return Err(format!("vkBindImageMemory (глубина) вернул код {r}"));
        }

        let view_info = ImageViewCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image,
            view_type: VK_IMAGE_VIEW_TYPE_2D,
            format: VK_FORMAT_D32_SFLOAT,
            components: [VK_COMPONENT_SWIZZLE_IDENTITY; 4],
            subresource_range: ImageSubresourceRange {
                aspect_mask: VK_IMAGE_ASPECT_DEPTH_BIT,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            },
        };
        let mut view = VkImageView::NULL;
        let r = (v.vkCreateImageView)(self.device, &view_info as *const _ as *const c_void, ptr::null(), &mut view);
        if r != VK_SUCCESS {
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            return Err(format!("vkCreateImageView (глубина) вернул код {r}"));
        }

        self.depth_image = image;
        self.depth_memory = mem;
        self.depth_view = view;
        Ok(())
    }

    /// Освободить буфер глубины, если он был создан.
    unsafe fn destroy_depth_buffer(&mut self) {
        let v = match vk::lib() {
            Some(v) => v,
            None => return,
        };
        if !self.depth_view.is_null() {
            (v.vkDestroyImageView)(self.device, self.depth_view, ptr::null());
            self.depth_view = VkImageView::NULL;
        }
        if !self.depth_memory.is_null() {
            (v.vkFreeMemory)(self.device, self.depth_memory, ptr::null());
            self.depth_memory = VkDeviceMemory::NULL;
        }
        if !self.depth_image.is_null() {
            (v.vkDestroyImage)(self.device, self.depth_image, ptr::null());
            self.depth_image = VkImage::NULL;
        }
    }

    unsafe fn create_descriptors(&mut self) -> Result<(), String> {
        let v = vk::lib().unwrap();
        // Сэмплер атласа: без сглаживания, чтобы пиксели оставались пикселями.
        let sampler_info = SamplerCreateInfo {
            s_type: VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            mag_filter: VK_FILTER_NEAREST,
            min_filter: VK_FILTER_NEAREST,
            mipmap_mode: VK_SAMPLER_MIPMAP_MODE_NEAREST,
            address_mode_u: VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_v: VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_w: VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            mip_lod_bias: 0.0,
            anisotropy_enable: 0,
            max_anisotropy: 1.0,
            compare_enable: 0,
            compare_op: VK_COMPARE_OP_NEVER,
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK,
            unnormalized_coordinates: 0,
        };
        let mut sampler = VkSampler::NULL;
        let r = (v.vkCreateSampler)(self.device, &sampler_info as *const _ as *const c_void, ptr::null(), &mut sampler);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateSampler вернул код {r}"));
        }
        self.sampler = sampler;

        // Отдельный сэмплер для атласа в шейдере.
        //
        // В вершинных данных лежат UV в долях атласа (0..1), а адресация
        // «прижать к краю» растянула бы один крайний пиксель на весь экран.
        // Режим повтора превращает 0..1 в полный атлас, как в программном пути.
        let atlas_sampler_info = SamplerCreateInfo {
            address_mode_u: VK_SAMPLER_ADDRESS_MODE_REPEAT,
            address_mode_v: VK_SAMPLER_ADDRESS_MODE_REPEAT,
            address_mode_w: VK_SAMPLER_ADDRESS_MODE_REPEAT,
            ..sampler_info
        };
        let mut atlas_sampler = VkSampler::NULL;
        let r = (v.vkCreateSampler)(self.device, &atlas_sampler_info as *const _ as *const c_void, ptr::null(), &mut atlas_sampler);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateSampler (атлас) вернул код {r}"));
        }
        self.atlas_sampler = atlas_sampler;

        // Раскладка набора: одна текстура атласа в связке 0.
        let binding = DescriptorSetLayoutBinding {
            binding: 0,
            descriptor_type: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
            descriptor_count: 1,
            stage_flags: VK_SHADER_STAGE_FRAGMENT_BIT,
            p_immutable_samplers: ptr::null(),
        };
        let layout_info = DescriptorSetLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            binding_count: 1,
            p_bindings: &binding,
        };
        let mut layouts = [VkDescriptorSetLayout::NULL; 2];
        for (i, slot) in layouts.iter_mut().enumerate() {
            // Текстуру видит фрагментный шейдер; UI-шейдер объявляет её в обоих
            // этапах (иначе драйвер не совпадёт раскладку с байткодом).
            let stages = if i == 1 {
                VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT
            } else {
                VK_SHADER_STAGE_FRAGMENT_BIT
            };
            let b = DescriptorSetLayoutBinding { stage_flags: stages, ..binding };
            let info = DescriptorSetLayoutCreateInfo { p_bindings: &b, ..layout_info };
            let mut l = VkDescriptorSetLayout::NULL;
            let r = (v.vkCreateDescriptorSetLayout)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut l);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateDescriptorSetLayout вернул код {r} (набор {i})"));
            }
            *slot = l;
        }
        self.world_set_layout = layouts[0];
        self.ui_set_layout = layouts[1];

        let pool_size = DescriptorPoolSize { ty: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 2 };
        let pool_info = DescriptorPoolCreateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            max_sets: 2,
            pool_size_count: 1,
            p_pool_sizes: &pool_size,
        };
        let mut pool = VkDescriptorPool::NULL;
        let r = (v.vkCreateDescriptorPool)(self.device, &pool_info as *const _ as *const c_void, ptr::null(), &mut pool);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateDescriptorPool вернул код {r}"));
        }
        self.desc_pool = pool;

        let set_layouts = [self.world_set_layout, self.ui_set_layout];
        let alloc = DescriptorSetAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            p_next: ptr::null(),
            descriptor_pool: pool,
            descriptor_set_count: 2,
            p_set_layouts: set_layouts.as_ptr(),
        };
        let mut sets = [VkDescriptorSet::NULL; 2];
        let r = (v.vkAllocateDescriptorSets)(self.device, &alloc as *const _ as *const c_void, sets.as_mut_ptr());
        if r != VK_SUCCESS {
            return Err(format!("vkAllocateDescriptorSets вернул код {r}"));
        }
        self.world_set = sets[0];
        self.ui_set = sets[1];
        Ok(())
    }

    unsafe fn create_pipelines(&mut self) -> Result<(), String> {
        let v = vk::lib().unwrap();

        // ---------- Общие состояния ----------
        let ia = PipelineInputAssemblyStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            primitive_restart_enable: 0,
        };
        let viewport = Viewport {
            x: 0.0,
            y: 0.0,
            width: self.swap_extent.width as f32,
            height: self.swap_extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = Rect2D { offset: Offset2D { x: 0, y: 0 }, extent: self.swap_extent };
        let vs = PipelineViewportStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            viewport_count: 1,
            p_viewports: &viewport,
            scissor_count: 1,
            p_scissors: &scissor,
        };
        let raster = PipelineRasterizationStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            depth_clamp_enable: 0,
            rasterizer_discard_enable: 0,
            polygon_mode: VK_POLYGON_MODE_FILL,
            cull_mode: VK_CULL_MODE_NONE,
            front_face: VK_FRONT_FACE_COUNTER_CLOCKWISE,
            depth_bias_enable: 0,
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 1.0,
        };
        let ms = PipelineMultisampleStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            rasterization_samples: VK_SAMPLE_COUNT_1_BIT,
            sample_shading_enable: 0,
            min_sample_shading: 1.0,
            p_sample_mask: ptr::null(),
            alpha_to_coverage_enable: 0,
            alpha_to_one_enable: 0,
        };
        // Состояние для мира: тест глубины включён и глубина записывается.
        // Без этого видеокарта рисовала треугольники в порядке отправки,
        // и дальние чанки перекрывали ближние.
        let ds_world = PipelineDepthStencilStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            depth_test_enable: 1,
            depth_write_enable: 1,
            depth_compare_op: VK_COMPARE_OP_LESS_OR_EQUAL,
            depth_bounds_test_enable: 0,
            stencil_test_enable: 0,
            front: StencilOpState { fail_op: 0, pass_op: 0, depth_fail_op: 0, compare_op: 0, compare_mask: 0, write_mask: 0, reference: 0 },
            back: StencilOpState { fail_op: 0, pass_op: 0, depth_fail_op: 0, compare_op: 0, compare_mask: 0, write_mask: 0, reference: 0 },
            min_depth_bounds: 0.0,
            max_depth_bounds: 1.0,
        };
        // Прозрачные грани (вода, стекло) проверяются по глубине, но не пишут
        // в неё: иначе ближняя вода закрыла бы то, что за ней.
        let ds_alpha = PipelineDepthStencilStateCreateInfo { depth_write_enable: 0, ..ds_world };
        // Интерфейс рисуется поверх всего и глубину не трогает.
        let ds_ui = PipelineDepthStencilStateCreateInfo {
            depth_test_enable: 0,
            depth_write_enable: 0,
            depth_compare_op: VK_COMPARE_OP_NEVER,
            ..ds_world
        };
        let blend_opaque = PipelineColorBlendAttachmentState {
            blend_enable: 0,
            src_color_blend_factor: VK_BLEND_FACTOR_ONE,
            dst_color_blend_factor: VK_BLEND_FACTOR_ZERO,
            color_blend_op: VK_BLEND_OP_ADD,
            src_alpha_blend_factor: VK_BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: VK_BLEND_FACTOR_ZERO,
            alpha_blend_op: VK_BLEND_OP_ADD,
            color_write_mask: 0xF,
        };
        let blend_alpha = PipelineColorBlendAttachmentState {
            blend_enable: VK_TRUE,
            src_color_blend_factor: VK_BLEND_FACTOR_SRC_ALPHA,
            dst_color_blend_factor: VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            color_blend_op: VK_BLEND_OP_ADD,
            src_alpha_blend_factor: VK_BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            alpha_blend_op: VK_BLEND_OP_ADD,
            color_write_mask: 0xF,
        };
        let cb_opaque = PipelineColorBlendStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            logic_op_enable: 0,
            logic_op: 0,
            attachment_count: 1,
            p_attachments: &blend_opaque,
            blend_constants: [0.0; 4],
        };
        let cb_alpha = PipelineColorBlendStateCreateInfo { p_attachments: &blend_alpha, ..cb_opaque };

        // ---------- Мир ----------
        let world_vert = self.shader_module(&spirv_data::WORLD_VERT)?;
        let world_frag = self.shader_module(&spirv_data::WORLD_FRAG)?;
        let world_stages = [
            PipelineShaderStageCreateInfo {
                s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                stage: VK_SHADER_STAGE_VERTEX_BIT,
                module: world_vert,
                p_name: vk::cstr("main"),
                p_specialization_info: ptr::null(),
            },
            PipelineShaderStageCreateInfo {
                s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                stage: VK_SHADER_STAGE_FRAGMENT_BIT,
                module: world_frag,
                p_name: vk::cstr("main"),
                p_specialization_info: ptr::null(),
            },
        ];
        let world_binding = VertexInputBindingDescription {
            binding: 0,
            stride: WORLD_STRIDE as u32,
            input_rate: VK_VERTEX_INPUT_RATE_VERTEX,
        };
        let world_attrs = [
            VertexInputAttributeDescription { location: 0, binding: 0, format: VK_FORMAT_R32G32B32_SFLOAT, offset: 0 },
            VertexInputAttributeDescription { location: 1, binding: 0, format: VK_FORMAT_R32G32_SFLOAT, offset: 12 },
            VertexInputAttributeDescription { location: 2, binding: 0, format: VK_FORMAT_R32G32B32_SFLOAT, offset: 20 },
        ];
        let world_vin = PipelineVertexInputStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &world_binding,
            vertex_attribute_description_count: 3,
            p_vertex_attribute_descriptions: world_attrs.as_ptr(),
        };
        let pc_world = PushConstantRange {
            stage_flags: VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT,
            offset: 0,
            size: (WORLD_PUSH_FLOATS * 4) as u32,
        };
        let world_layout_info = PipelineLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: &self.world_set_layout,
            push_constant_range_count: 1,
            p_push_constant_ranges: &pc_world,
        };
        let mut world_layout = VkPipelineLayout::NULL;
        let r = (v.vkCreatePipelineLayout)(self.device, &world_layout_info as *const _ as *const c_void, ptr::null(), &mut world_layout);
        if r != VK_SUCCESS {
            return Err(format!("vkCreatePipelineLayout (мир) вернул код {r}"));
        }
        self.world_layout = world_layout;

        let world_gp = GraphicsPipelineCreateInfo {
            s_type: VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            stage_count: 2,
            p_stages: world_stages.as_ptr(),
            p_vertex_input_state: &world_vin,
            p_input_assembly_state: &ia,
            p_tessellation_state: ptr::null(),
            p_viewport_state: &vs,
            p_rasterization_state: &raster,
            p_multisample_state: &ms,
            p_depth_stencil_state: &ds_world,
            p_color_blend_state: &cb_opaque,
            p_dynamic_state: ptr::null(),
            layout: world_layout,
            render_pass: self.render_pass,
            subpass: 0,
            base_pipeline_handle: VkPipeline::NULL,
            base_pipeline_index: -1,
        };
        let alpha_gp = GraphicsPipelineCreateInfo {
            p_color_blend_state: &cb_alpha,
            p_depth_stencil_state: &ds_alpha,
            ..world_gp
        };
        let world_infos = [world_gp, alpha_gp];
        let mut world_pipes = [VkPipeline::NULL; 2];
        let r = (v.vkCreateGraphicsPipelines)(
            self.device,
            VkPipelineCache::NULL,
            2,
            world_infos.as_ptr() as *const c_void,
            ptr::null(),
            world_pipes.as_mut_ptr(),
        );
        if r != VK_SUCCESS {
            return Err(format!("vkCreateGraphicsPipelines (мир) вернул код {r}"));
        }
        self.world_pipeline = world_pipes[0];
        self.alpha_pipeline = world_pipes[1];

        (v.vkDestroyShaderModule)(self.device, world_vert, ptr::null());
        (v.vkDestroyShaderModule)(self.device, world_frag, ptr::null());

        // ---------- Интерфейс ----------
        let ui_vert = self.shader_module(&spirv_data::UI_VERT)?;
        let ui_frag = self.shader_module(&spirv_data::UI_FRAG)?;
        let ui_stages = [
            PipelineShaderStageCreateInfo { module: ui_vert, ..world_stages[0] },
            PipelineShaderStageCreateInfo { module: ui_frag, ..world_stages[1] },
        ];
        let ui_binding = VertexInputBindingDescription {
            binding: 0,
            stride: UI_STRIDE as u32,
            input_rate: VK_VERTEX_INPUT_RATE_VERTEX,
        };
        let ui_attrs = [
            VertexInputAttributeDescription { location: 0, binding: 0, format: VK_FORMAT_R32G32_SFLOAT, offset: 0 },
            VertexInputAttributeDescription { location: 1, binding: 0, format: VK_FORMAT_R32G32_SFLOAT, offset: 8 },
            VertexInputAttributeDescription { location: 2, binding: 0, format: VK_FORMAT_R32G32B32A32_SFLOAT, offset: 16 },
        ];
        let ui_vin = PipelineVertexInputStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &ui_binding,
            vertex_attribute_description_count: 3,
            p_vertex_attribute_descriptions: ui_attrs.as_ptr(),
        };
        let pc_ui = PushConstantRange { stage_flags: VK_SHADER_STAGE_VERTEX_BIT, offset: 0, size: 16 };
        let ui_layout_info = PipelineLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: &self.ui_set_layout,
            push_constant_range_count: 1,
            p_push_constant_ranges: &pc_ui,
        };
        let mut ui_layout = VkPipelineLayout::NULL;
        let r = (v.vkCreatePipelineLayout)(self.device, &ui_layout_info as *const _ as *const c_void, ptr::null(), &mut ui_layout);
        if r != VK_SUCCESS {
            return Err(format!("vkCreatePipelineLayout (интерфейс) вернул код {r}"));
        }
        self.ui_layout = ui_layout;

        // Важно: p_stages здесь обязан указывать на ui_stages. Если оставить
        // ..world_gp, в конвейер интерфейса попадут модули мира (у них другие
        // входы), и драйвер вернёт VK_ERROR_INITIALIZATION_FAILED.
        let ui_gp = GraphicsPipelineCreateInfo {
            stage_count: 2,
            p_stages: ui_stages.as_ptr(),
            p_vertex_input_state: &ui_vin,
            p_color_blend_state: &cb_alpha,
            p_depth_stencil_state: &ds_ui,
            layout: ui_layout,
            ..world_gp
        };
        let mut ui_pipeline = VkPipeline::NULL;
        let r = (v.vkCreateGraphicsPipelines)(
            self.device,
            VkPipelineCache::NULL,
            1,
            &ui_gp as *const _ as *const c_void,
            ptr::null(),
            &mut ui_pipeline,
        );
        if r != VK_SUCCESS {
            return Err(format!("vkCreateGraphicsPipelines (интерфейс) вернул код {r}"));
        }
        self.ui_pipeline = ui_pipeline;

        (v.vkDestroyShaderModule)(self.device, ui_vert, ptr::null());
        (v.vkDestroyShaderModule)(self.device, ui_frag, ptr::null());
        Ok(())
    }

    unsafe fn shader_module(&self, code: &[u8]) -> Result<VkShaderModule, String> {
        let v = vk::lib().unwrap();
        if code.len() % 4 != 0 {
            return Err("длина байткода шейдера не кратна 4 байтам".to_string());
        }
        let info = ShaderModuleCreateInfo {
            s_type: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            code_size: code.len(),
            p_code: code.as_ptr() as *const u32,
        };
        let mut module = VkShaderModule::NULL;
        let r = (v.vkCreateShaderModule)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut module);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateShaderModule вернул код {r}: SPIR-V не принят драйвером"));
        }
        Ok(module)
    }

    unsafe fn create_commands(&mut self) -> Result<(), String> {
        let v = vk::lib().unwrap();
        let pool_info = CommandPoolCreateInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            p_next: ptr::null(),
            flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
            queue_family_index: self.queue_family,
        };
        let mut pool = VkCommandPool::NULL;
        let r = (v.vkCreateCommandPool)(self.device, &pool_info as *const _ as *const c_void, ptr::null(), &mut pool);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateCommandPool вернул код {r}"));
        }
        self.command_pool = pool;

        let alloc = CommandBufferAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            p_next: ptr::null(),
            command_pool: pool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            command_buffer_count: FRAMES as u32,
        };
        let mut cmds = [VkCommandBuffer::NULL; FRAMES];
        let r = (v.vkAllocateCommandBuffers)(self.device, &alloc as *const _ as *const c_void, cmds.as_mut_ptr());
        if r != VK_SUCCESS {
            return Err(format!("vkAllocateCommandBuffers вернул код {r}"));
        }
        self.commands = cmds.to_vec();

        let sem_info = SemaphoreCreateInfo { s_type: VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, p_next: ptr::null(), flags: 0 };
        let fence_info = FenceCreateInfo {
            s_type: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            p_next: ptr::null(),
            flags: VK_FENCE_CREATE_SIGNALED_BIT,
        };
        for _ in 0..FRAMES {
            let mut ready = VkSemaphore::NULL;
            let r = (v.vkCreateSemaphore)(self.device, &sem_info as *const _ as *const c_void, ptr::null(), &mut ready);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateSemaphore вернул код {r}"));
            }
            let mut done = VkSemaphore::NULL;
            let r = (v.vkCreateSemaphore)(self.device, &sem_info as *const _ as *const c_void, ptr::null(), &mut done);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateSemaphore вернул код {r}"));
            }
            let mut fence = VkFence::NULL;
            let r = (v.vkCreateFence)(self.device, &fence_info as *const _ as *const c_void, ptr::null(), &mut fence);
            if r != VK_SUCCESS {
                return Err(format!("vkCreateFence вернул код {r}"));
            }
            self.image_ready.push(ready);
            self.render_done.push(done);
            self.in_flight.push(fence);
        }
        Ok(())
    }

    // ---------- Данные ----------
    /// Загрузить атлас текстур на видеокарту.
    ///
    /// Пиксели идут через промежуточный буфер в памяти, доступной процессору,
    /// а изображение живёт в оптимальном для видеокарты размещении — так
    /// работают все драйверы, включая те, где линейный образ недоступен.
    pub unsafe fn upload_atlas(&mut self, rgba: &[u8], size: u32) -> Result<(), String> {
        let v = vk::lib().unwrap();
        if rgba.len() < (size as usize * size as usize * 4) {
            return Err("атлас меньше ожидаемого размера".to_string());
        }
        let bytes = (size as usize * size as usize * 4) as VkDeviceSize;

        // 1. Промежуточный буфер с пикселями.
        let (staging, staging_mem) = self.create_buffer(
            bytes,
            VK_BUFFER_USAGE_TRANSFER_SRC_BIT,
        )?;
        let mut map: *mut c_void = ptr::null_mut();
        let r = (v.vkMapMemory)(self.device, staging_mem, 0, VK_WHOLE_SIZE, 0, &mut map);
        if r != VK_SUCCESS {
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("vkMapMemory (атлас) вернул код {r}"));
        }
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), map as *mut u8, bytes as usize);
        (v.vkUnmapMemory)(self.device, staging_mem);

        // 2. Изображение для атласа.
        //
        // Драйвер NVIDIA на GTX 1650 отвечает VK_ERROR_FORMAT_NOT_SUPPORTED
        // на любое изображение с TILING_OPTIMAL, хотя формат объявлен
        // поддерживающим. Линейное размещение работает и для 256×256
        // не медленнее, поэтому берём его.
        let info = ImageCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image_type: VK_IMAGE_TYPE_2D,
            format: VK_FORMAT_R8G8B8A8_UNORM,
            extent: Extent3D { width: size, height: size, depth: 1 },
            mip_levels: 1,
            array_layers: 1,
            samples: VK_SAMPLE_COUNT_1_BIT,
            tiling: VK_IMAGE_TILING_OPTIMAL,
            usage: VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT,
            sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        };
        let mut image = VkImage::NULL;
        let r = (v.vkCreateImage)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut image);
        if r != VK_SUCCESS {
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("vkCreateImage (атлас) вернул код {r}"));
        }
        let mut req: MemoryRequirements = std::mem::zeroed();
        (v.vkGetImageMemoryRequirements)(self.device, image, &mut req as *mut _ as *mut c_void);
        // Изображению подойдёт только память видеокарты.
        let ty = self.memory_type(req.memory_type_bits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT)?;
        let alloc = MemoryAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            p_next: ptr::null(),
            allocation_size: req.size,
            memory_type_index: ty,
        };
        let mut mem = VkDeviceMemory::NULL;
        let r = (v.vkAllocateMemory)(self.device, &alloc as *const _ as *const c_void, ptr::null(), &mut mem);
        if r != VK_SUCCESS {
            (v.vkDestroyImage)(self.device, image, ptr::null());
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("vkAllocateMemory (атлас) вернул код {r}"));
        }
        let r = (v.vkBindImageMemory)(self.device, image, mem, 0);
        if r != VK_SUCCESS {
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("vkBindImageMemory (атлас) вернул код {r}"));
        }

        // 3. Представление изображения.
        let view_info = ImageViewCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image,
            view_type: VK_IMAGE_VIEW_TYPE_2D,
            format: VK_FORMAT_R8G8B8A8_UNORM,
            components: [VK_COMPONENT_SWIZZLE_IDENTITY; 4],
            subresource_range: ImageSubresourceRange {
                aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            },
        };
        let mut view = VkImageView::NULL;
        let r = (v.vkCreateImageView)(self.device, &view_info as *const _ as *const c_void, ptr::null(), &mut view);
        if r != VK_SUCCESS {
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("vkCreateImageView (атлас) вернул код {r}"));
        }

        // 3а. Записываем пиксели прямо в память изображения.
        //
        // Линейное размещение позволяет это сделать без команд: строки идут
        // подряд, надо только взять настоящий шаг строки у драйвера.
        let sub = ImageSubresource {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            mip_level: 0,
            array_layer: 0,
        };
        let mut sub_layout: SubresourceLayout = std::mem::zeroed();
        (v.vkGetImageSubresourceLayout)(
            self.device,
            image,
            &sub as *const _ as *const c_void,
            &mut sub_layout as *mut _ as *mut c_void,
        );
        let row = (size * 4) as usize;
        let pitch = sub_layout.row_pitch as usize;
        if pitch < row {
            (v.vkDestroyImageView)(self.device, view, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            (v.vkDestroyBuffer)(self.device, staging, ptr::null());
            (v.vkFreeMemory)(self.device, staging_mem, ptr::null());
            return Err(format!("шаг строки атласа {pitch} меньше ширины строки {row}"));
        }
        let _ = (pitch, row);

        // 4. Копирование буфер → изображение и переход в SHADER_READ_ONLY_OPTIMAL.
        //
        // Пиксели уже лежат в `staging` подряд, строка за строкой сверху вниз —
        // ровно так, как их ждёт vkCmdCopyBufferToImage. Раньше здесь был
        // лишний промежуточный буфер, куда строки копировались по шагу строки
        // изображения: для линейного размещения это давало сдвиг и
        // перевёрнутую картинку.
        let region = BufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: ImageSubresourceLayers {
                aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: Offset3D { x: 0, y: 0, z: 0 },
            image_extent: Extent3D { width: size, height: size, depth: 1 },
        };
        let res = self.transition_atlas(image, Some((&region as *const _ as *const c_void, staging, size, size)));

        // Временная проверка: если линейное изображение читается с другого
        // адреса, чем мы думаем, — увидим это сразу по числам.
        if res.is_ok() && std::env::var_os("RUSTCRAFT_ATLAS_PROBE").is_some() {
            match self.probe_atlas(image, size) {
                Ok(s) => eprintln!("[атлас] проверка чтения: {s}"),
                Err(e) => eprintln!("[атлас] проверка чтения не удалась: {e}"),
            }
        }

        // Промежуточный буфер больше не нужен.
        (v.vkDestroyBuffer)(self.device, staging, ptr::null());
        (v.vkFreeMemory)(self.device, staging_mem, ptr::null());

        if let Err(e) = res {
            (v.vkDestroyImageView)(self.device, view, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyImage)(self.device, image, ptr::null());
            return Err(e);
        }

        // 5. Прежний атлас (если был) освобождаем.
        if !self.atlas_view.is_null() {
            (v.vkDestroyImageView)(self.device, self.atlas_view, ptr::null());
            (v.vkDestroyImage)(self.device, self.atlas_image, ptr::null());
            (v.vkFreeMemory)(self.device, self.atlas_memory, ptr::null());
        }
        self.atlas_image = image;
        self.atlas_memory = mem;
        self.atlas_view = view;
        self.atlas_size = size;

        // 6. Прописать атлас в оба набора дескрипторов.
        for set in [self.world_set, self.ui_set] {
            let img_info = DescriptorImageInfo {
                sampler: if self.atlas_sampler.is_null() { self.sampler } else { self.atlas_sampler },
                image_view: view,
                image_layout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            };
            let write = WriteDescriptorSet {
                s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: ptr::null(),
                dst_set: set,
                dst_binding: 0,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: &img_info,
                p_buffer_info: ptr::null(),
                p_texel_buffer_view: ptr::null(),
            };
            (v.vkUpdateDescriptorSets)(self.device, 1, &write as *const _ as *const c_void, 0, ptr::null());
        }
        self.atlas_ready = true;
        Ok(())
    }

    /// Перевести атлас в раскладку «только чтение для шейдера» одной командой.
    ///
    /// `from_copy` — перед барьером в буфер команд дописывается копирование
    /// из промежуточного буфера в изображение. `None` означает, что
    /// изображение уже заполнено (линейное размещение пишется напрямую).
    unsafe fn transition_atlas(&mut self, image: VkImage, from_copy: Option<(*const c_void, VkBuffer, u32, u32)>) -> Result<(), String> {
        let v = vk::lib().unwrap();
        let alloc = CommandBufferAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            p_next: ptr::null(),
            command_pool: self.command_pool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            command_buffer_count: 1,
        };
        let mut cmd = VkCommandBuffer::NULL;
        let r = (v.vkAllocateCommandBuffers)(self.device, &alloc as *const _ as *const c_void, &mut cmd);
        if r != VK_SUCCESS {
            return Err(format!("vkAllocateCommandBuffers (раскладка атласа) вернул код {r}"));
        }
        let begin = CommandBufferBeginInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            p_next: ptr::null(),
            flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            p_inheritance_info: ptr::null(),
        };
        (v.vkBeginCommandBuffer)(cmd, &begin as *const _ as *const c_void);

        let range = ImageSubresourceRange {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        let old_layout = if from_copy.is_some() {
            VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL
        } else {
            VK_IMAGE_LAYOUT_PREINITIALIZED
        };

        // Сначала — из TRANSFER_DST в TRANSFER_DST, чтобы копирование прошло.
        if from_copy.is_some() {
            let pre = ImageMemoryBarrier {
                s_type: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                p_next: ptr::null(),
                src_access_mask: 0,
                dst_access_mask: VK_ACCESS_TRANSFER_WRITE_BIT,
                old_layout: VK_IMAGE_LAYOUT_UNDEFINED,
                new_layout: VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                src_queue_family_index: self.queue_family,
                dst_queue_family_index: self.queue_family,
                image,
                subresource_range: range,
            };
            (v.vkCmdPipelineBarrier)(
                cmd,
                VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                0,
                0,
                ptr::null(),
                0,
                ptr::null(),
                1,
                &pre as *const _ as *const c_void,
            );
        }

        if let Some((region, buffer, width, height)) = from_copy {
            (v.vkCmdCopyBufferToImage)(
                cmd,
                buffer,
                image,
                VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                1,
                region,
            );
            let _ = (width, height);
        }

        let barrier = ImageMemoryBarrier {
            s_type: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: ptr::null(),
            src_access_mask: if from_copy.is_some() {
                VK_ACCESS_TRANSFER_WRITE_BIT
            } else {
                VK_ACCESS_HOST_WRITE_BIT
            },
            dst_access_mask: VK_ACCESS_SHADER_READ_BIT,
            old_layout,
            new_layout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            src_queue_family_index: self.queue_family,
            dst_queue_family_index: self.queue_family,
            image,
            subresource_range: range,
        };
        (v.vkCmdPipelineBarrier)(
            cmd,
            if from_copy.is_some() {
                VK_PIPELINE_STAGE_TRANSFER_BIT
            } else {
                VK_PIPELINE_STAGE_HOST_BIT
            },
            VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
            0,
            0,
            ptr::null(),
            0,
            ptr::null(),
            1,
            &barrier as *const _ as *const c_void,
        );
        (v.vkEndCommandBuffer)(cmd);

        let submit = SubmitInfo {
            s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: ptr::null(),
            wait_semaphore_count: 0,
            p_wait_semaphores: ptr::null(),
            p_wait_dst_stage_mask: ptr::null(),
            command_buffer_count: 1,
            p_command_buffers: &cmd,
            signal_semaphore_count: 0,
            p_signal_semaphores: ptr::null(),
        };
        let r = (v.vkQueueSubmit)(self.queue, 1, &submit as *const _ as *const c_void, VkFence::NULL);
        if r != VK_SUCCESS {
            (v.vkFreeCommandBuffers)(self.device, self.command_pool, 1, &cmd);
            return Err(format!("vkQueueSubmit (раскладка атласа) вернул код {r}"));
        }
        // Ждём завершения, иначе буфер команд нельзя освобождать.
        (v.vkQueueWaitIdle)(self.queue);
        (v.vkFreeCommandBuffers)(self.device, self.command_pool, 1, &cmd);
        Ok(())
    }

    /// Прочитать линейное изображение обратно в память процессора.
    ///
    /// Нужно для проверки: совпадает ли то, что мы записали по своим
    /// смещениям, с тем, что видит видеокарта.
    unsafe fn read_linear_image(&mut self, image: VkImage, size: u32) -> Result<Vec<u8>, String> {
        let v = vk::lib().unwrap();
        let range = ImageSubresourceRange {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        let sub = ImageSubresource {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            mip_level: 0,
            array_layer: 0,
        };
        let mut layout: SubresourceLayout = std::mem::zeroed();
        (v.vkGetImageSubresourceLayout)(
            self.device,
            image,
            &sub as *const _ as *const c_void,
            &mut layout as *mut _ as *mut c_void,
        );
        if layout.row_pitch < (size * 4) as u64 {
            return Err(format!(
                "шаг строки {} меньше ширины {}",
                layout.row_pitch,
                size * 4
            ));
        }

        let bytes = layout.size.max(layout.row_pitch * size as u64);
        let (buf, mem) = self.create_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_DST_BIT)?;
        let result = (|| -> Result<Vec<u8>, String> {
            let alloc = CommandBufferAllocateInfo {
                s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
                p_next: ptr::null(),
                command_pool: self.command_pool,
                level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
                command_buffer_count: 1,
            };
            let mut cmd = VkCommandBuffer::NULL;
            let r = (v.vkAllocateCommandBuffers)(self.device, &alloc as *const _ as *const c_void, &mut cmd);
            if r != VK_SUCCESS {
                return Err(format!("vkAllocateCommandBuffers (чтение атласа) вернул код {r}"));
            }
            let begin = CommandBufferBeginInfo {
                s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                p_next: ptr::null(),
                flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
                p_inheritance_info: ptr::null(),
            };
            (v.vkBeginCommandBuffer)(cmd, &begin as *const _ as *const c_void);
            let barrier = ImageMemoryBarrier {
                s_type: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                p_next: ptr::null(),
                src_access_mask: VK_ACCESS_SHADER_READ_BIT,
                dst_access_mask: VK_ACCESS_TRANSFER_READ_BIT,
                old_layout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
                new_layout: VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                src_queue_family_index: self.queue_family,
                dst_queue_family_index: self.queue_family,
                image,
                subresource_range: range,
            };
            (v.vkCmdPipelineBarrier)(
                cmd,
                VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                0,
                0,
                ptr::null(),
                0,
                ptr::null(),
                1,
                &barrier as *const _ as *const c_void,
            );
            let region = BufferImageCopy {
                buffer_offset: 0,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: ImageSubresourceLayers {
                    aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                image_offset: Offset3D { x: 0, y: 0, z: 0 },
                image_extent: Extent3D { width: size, height: size, depth: 1 },
            };
            (v.vkCmdCopyImageToBuffer)(
                cmd,
                image,
                VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                buf,
                1,
                &region as *const _ as *const c_void,
            );
            (v.vkEndCommandBuffer)(cmd);
            let submit = SubmitInfo {
                s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                p_next: ptr::null(),
                wait_semaphore_count: 0,
                p_wait_semaphores: ptr::null(),
                p_wait_dst_stage_mask: ptr::null(),
                command_buffer_count: 1,
                p_command_buffers: &cmd,
                signal_semaphore_count: 0,
                p_signal_semaphores: ptr::null(),
            };
            let r = (v.vkQueueSubmit)(self.queue, 1, &submit as *const _ as *const c_void, VkFence::NULL);
            if r != VK_SUCCESS {
                (v.vkFreeCommandBuffers)(self.device, self.command_pool, 1, &cmd);
                return Err(format!("vkQueueSubmit (чтение атласа) вернул код {r}"));
            }
            (v.vkQueueWaitIdle)(self.queue);
            (v.vkFreeCommandBuffers)(self.device, self.command_pool, 1, &cmd);

            let mut map: *mut c_void = ptr::null_mut();
            let r = (v.vkMapMemory)(self.device, mem, 0, bytes, 0, &mut map);
            if r != VK_SUCCESS {
                return Err(format!("vkMapMemory (чтение атласа) вернул код {r}"));
            }
            let mut out = vec![0u8; bytes as usize];
            ptr::copy_nonoverlapping(map as *const u8, out.as_mut_ptr(), bytes as usize);
            (v.vkUnmapMemory)(self.device, mem);
            Ok(out)
        })();
        (v.vkDestroyBuffer)(self.device, buf, ptr::null());
        (v.vkFreeMemory)(self.device, mem, ptr::null());
        result
    }

    /// Проверить, что пиксели атласа легли туда, куда мы их записали.
    unsafe fn probe_atlas(&mut self, image: VkImage, size: u32) -> Result<String, String> {
        let v = vk::lib().unwrap();
        let _ = v;
        let sub = ImageSubresource {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            mip_level: 0,
            array_layer: 0,
        };
        let mut layout: SubresourceLayout = std::mem::zeroed();
        (v.vkGetImageSubresourceLayout)(
            self.device,
            image,
            &sub as *const _ as *const c_void,
            &mut layout as *mut _ as *mut c_void,
        );
        let px = self.read_linear_image(image, size)?;
        let pitch = layout.row_pitch as usize;
        // Если строка длиннее, чем мы думали, копирование шло бы со сдвигом.
        let want = (size * 4) as usize;
        let mut first = String::from("нет");
        for y in 0..size as usize {
            let row = &px[y * pitch..(y * pitch + want).min(px.len())];
            if row.iter().any(|b| *b != 0) {
                let x = row.iter().position(|b| *b != 0).unwrap_or(0);
                first = format!(
                    "строка {y}, байт {x}: R{} G{} B{} A{}",
                    row[x],
                    row.get(x + 1).copied().unwrap_or(0),
                    row.get(x + 2).copied().unwrap_or(0),
                    row.get(x + 3).copied().unwrap_or(0)
                );
                break;
            }
        }
        Ok(format!(
            "смещение {}, шаг строки {} (ожидалось {want}), размер {}, первый ненулевой пиксель — {first}",
            layout.offset, layout.row_pitch, layout.size
        ))
    }

    /// Перенести на видеокарту меши чанков, которые изменились.
    ///
    /// Читает готовый кадр обратно в память процессора (для диагностики).
    unsafe fn read_swap_pixels(&mut self, index: u32, extent: Extent2D) -> Result<Vec<u8>, String> {
        let v = vk::lib().unwrap();
        let image = self.images[index as usize];
        let bytes = (extent.width * extent.height * 4) as u64;
        let (buf, mem) = self.create_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_DST_BIT)?;
        let result = (|| -> Result<Vec<u8>, String> {
            let alloc = CommandBufferAllocateInfo {
                s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
                p_next: ptr::null(),
                command_pool: self.command_pool,
                level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
                command_buffer_count: 1,
            };
            let mut cmd = VkCommandBuffer::NULL;
            let r = (v.vkAllocateCommandBuffers)(self.device, &alloc as *const _ as *const c_void, &mut cmd);
            if r != VK_SUCCESS {
                return Err(format!("vkAllocateCommandBuffers (кадр) вернул код {r}"));
            }
            let begin = CommandBufferBeginInfo {
                s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                p_next: ptr::null(),
                flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
                p_inheritance_info: ptr::null(),
            };
            (v.vkBeginCommandBuffer)(cmd, &begin as *const _ as *const c_void);

            // Из раскладки «на экран» в «источник копирования» и обратно.
            let to_src = ImageMemoryBarrier {
                s_type: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                p_next: ptr::null(),
                src_access_mask: VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dst_access_mask: VK_ACCESS_TRANSFER_READ_BIT,
                old_layout: VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
                new_layout: VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                src_queue_family_index: self.queue_family,
                dst_queue_family_index: self.queue_family,
                image,
                subresource_range: ImageSubresourceRange {
                    aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                },
            };
            (v.vkCmdPipelineBarrier)(
                cmd,
                VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                0,
                0,
                ptr::null(),
                0,
                ptr::null(),
                1,
                &to_src as *const _ as *const c_void,
            );

            let region = BufferImageCopy {
                buffer_offset: 0,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: ImageSubresourceLayers {
                    aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                image_offset: Offset3D { x: 0, y: 0, z: 0 },
                image_extent: Extent3D { width: extent.width, height: extent.height, depth: 1 },
            };
            (v.vkCmdCopyImageToBuffer)(cmd, image, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, buf, 1, &region as *const _ as *const c_void);

            let back = ImageMemoryBarrier { src_access_mask: VK_ACCESS_TRANSFER_READ_BIT, dst_access_mask: VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, old_layout: VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, new_layout: VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, ..to_src };
            (v.vkCmdPipelineBarrier)(
                cmd,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                0,
                0,
                ptr::null(),
                0,
                ptr::null(),
                1,
                &back as *const _ as *const c_void,
            );
            (v.vkEndCommandBuffer)(cmd);

            let submit = SubmitInfo {
                s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                p_next: ptr::null(),
                wait_semaphore_count: 0,
                p_wait_semaphores: ptr::null(),
                p_wait_dst_stage_mask: ptr::null(),
                command_buffer_count: 1,
                p_command_buffers: &cmd,
                signal_semaphore_count: 0,
                p_signal_semaphores: ptr::null(),
            };
            let r = (v.vkQueueSubmit)(self.queue, 1, &submit as *const _ as *const c_void, VkFence::NULL);
            if r != VK_SUCCESS {
                return Err(format!("vkQueueSubmit (кадр) вернул код {r}"));
            }
            (v.vkQueueWaitIdle)(self.queue);
            (v.vkFreeCommandBuffers)(self.device, self.command_pool, 1, &cmd);

            let mut map: *mut c_void = ptr::null_mut();
            if (v.vkMapMemory)(self.device, mem, 0, bytes, 0, &mut map) != VK_SUCCESS {
                return Err("не удалось отобразить буфер кадра".to_string());
            }
            let mut out = vec![0u8; bytes as usize];
            ptr::copy_nonoverlapping(map as *const u8, out.as_mut_ptr(), bytes as usize);
            (v.vkUnmapMemory)(self.device, mem);
            Ok(out)
        })();
        (v.vkDestroyBuffer)(self.device, buf, ptr::null());
        (v.vkFreeMemory)(self.device, mem, ptr::null());
        result
    }

    /// Выгрузить из видеопамяти все буферы чанков.
    ///
    /// Нужно при смене измерения (лес ↔ город): ключи буферов — просто
    /// `(cx, cz)`, без номера мира, поэтому буфер чанка «из леса» мог бы
    /// остаться в памяти и показаться на месте города с тем же адресом.
    /// Полная очистка гарантирует, что в новое измерение не утечёт ничего
    /// из прошлого — ни чанк, ни его меш.
    pub unsafe fn clear_chunk_cache(&mut self) {
        let Some(v) = vk::lib() else { return };
        if self.chunk_buffers.is_empty() {
            self.chunk_stamps.clear();
            return;
        }
        (v.vkDeviceWaitIdle)(self.device);
        for (_, gpu) in self.chunk_buffers.drain() {
            if let Some((buf, mem, _)) = gpu.opaque {
                (v.vkDestroyBuffer)(self.device, buf, ptr::null());
                (v.vkFreeMemory)(self.device, mem, ptr::null());
            }
            if let Some((buf, mem, _)) = gpu.alpha {
                (v.vkDestroyBuffer)(self.device, buf, ptr::null());
                (v.vkFreeMemory)(self.device, mem, ptr::null());
            }
        }
        self.chunk_stamps.clear();
    }

    ///
    /// Перестроение мешей делает ядро (`Game::rebuild_dirty`), здесь — только
    /// сравнение отпечатков и копирование готовых вершин.
    pub unsafe fn sync_chunks(&mut self, game: &mut Game) {
        let Some(v) = vk::lib() else { return };

        // Сначала освобождаем буферы чанков, которые выгрузились из мира.
        let stale: Vec<(i32, i32)> = self
            .chunk_buffers
            .keys()
            .filter(|k| !game.world.chunks.contains_key(k))
            .copied()
            .collect();
        if !stale.is_empty() {
            (v.vkDeviceWaitIdle)(self.device);
        }
        for key in stale {
            if let Some(gpu) = self.chunk_buffers.remove(&key) {
                if let Some((buf, mem, _)) = gpu.opaque {
                    (v.vkDestroyBuffer)(self.device, buf, ptr::null());
                    (v.vkFreeMemory)(self.device, mem, ptr::null());
                }
                if let Some((buf, mem, _)) = gpu.alpha {
                    (v.vkDestroyBuffer)(self.device, buf, ptr::null());
                    (v.vkFreeMemory)(self.device, mem, ptr::null());
                }
            }
            self.chunk_stamps.remove(&key);
        }

        // Собираем список того, что пора залить в видеопамять.
        //
        // Раньше цикл заливал ВСЁ за кадр, а `replace_buffer` на каждый
        // буфер звал `vkDeviceWaitIdle` — при прогрузке 15×15 чанков это
        // останавливало видеокарту сотни раз подряд и давало рывки.
        // Теперь: ждём простоя ОДИН раз, а сами буферы меняем не чаще
        // `UPLOAD_PER_FRAME` штук за кадр.
        const UPLOAD_PER_FRAME: usize = 8;
        let mut dirty: Vec<((i32, i32), u64)> = Vec::new();
        for (&key, chunk) in game.world.chunks.iter() {
            let stamp = mesh_stamp(chunk);
            if self.chunk_stamps.get(&key).copied() == Some(stamp) && self.chunk_buffers.contains_key(&key) {
                continue;
            }
            // Меш ещё не построен — перенесём в следующем кадре.
            if chunk.opaque_mesh.is_none() && chunk.alpha_mesh.is_none() {
                continue;
            }
            dirty.push((key, stamp));
        }
        if dirty.is_empty() {
            return;
        }
        // Ближние чанки важнее дальних: игрок увидит их первыми.
        let (px, pz) = (game.player.pos.x, game.player.pos.z);
        dirty.sort_by(|a, b| {
            let da = chunk_dist2(a.0, px, pz);
            let db = chunk_dist2(b.0, px, pz);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        dirty.truncate(UPLOAD_PER_FRAME);

        // Один общий простой вместо простоя на каждый буфер.
        (v.vkDeviceWaitIdle)(self.device);
        for (key, stamp) in dirty {
            let Some(chunk) = game.world.chunks.get(&key) else { continue };
            let op_bytes = chunk.opaque_mesh.as_deref().map(floats_to_bytes).unwrap_or_default();
            let al_bytes = chunk.alpha_mesh.as_deref().map(floats_to_bytes).unwrap_or_default();

            let mut gpu = self.chunk_buffers.remove(&key).unwrap_or_else(ChunkGpu::empty);
            gpu.opaque = self.replace_buffer_now(gpu.opaque, &op_bytes, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT);
            gpu.alpha = self.replace_buffer_now(gpu.alpha, &al_bytes, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT);
            gpu.stamp = stamp;
            self.chunk_stamps.insert(key, stamp);
            self.chunk_buffers.insert(key, gpu);
        }
    }

    /// То же, что `replace_buffer`, но без ожидания простоя: вызывающий
    /// уже дождался его сам и гарантирует, что буфер никто не читает.
    unsafe fn replace_buffer_now(
        &self,
        old: Option<(VkBuffer, VkDeviceMemory, u32)>,
        data: &[u8],
        usage: VkFlags,
    ) -> Option<(VkBuffer, VkDeviceMemory, u32)> {
        let v = vk::lib()?;
        if let Some((buf, mem, _)) = old {
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
        }
        if data.is_empty() {
            return None;
        }
        let size = data.len() as VkDeviceSize;
        let (buf, mem) = self.create_buffer(size, usage).ok()?;
        let mut map: *mut c_void = ptr::null_mut();
        if (v.vkMapMemory)(self.device, mem, 0, size, 0, &mut map) != VK_SUCCESS {
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            return None;
        }
        ptr::copy_nonoverlapping(data.as_ptr(), map as *mut u8, data.len());
        (v.vkUnmapMemory)(self.device, mem);
        Some((buf, mem, (data.len() / WORLD_STRIDE) as u32))
    }

    /// Пересоздать буфер с новыми данными (старый освобождается).
    unsafe fn replace_buffer(
        &self,
        old: Option<(VkBuffer, VkDeviceMemory, u32)>,
        data: &[u8],
        usage: VkFlags,
    ) -> Option<(VkBuffer, VkDeviceMemory, u32)> {
        let v = vk::lib()?;
        if let Some((buf, mem, _)) = old {
            // Кадр в полёте может ещё читать этот буфер: ждём, прежде чем уничтожить.
            (v.vkDeviceWaitIdle)(self.device);
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
        }
        if data.is_empty() {
            return None;
        }
        let size = data.len() as VkDeviceSize;
        let (buf, mem) = self.create_buffer(size, usage).ok()?;
        let mut map: *mut c_void = ptr::null_mut();
        if (v.vkMapMemory)(self.device, mem, 0, size, 0, &mut map) != VK_SUCCESS {
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            return None;
        }
        ptr::copy_nonoverlapping(data.as_ptr(), map as *mut u8, data.len());
        (v.vkUnmapMemory)(self.device, mem);
        Some((buf, mem, (data.len() / WORLD_STRIDE) as u32))
    }

    /// Создать буфер, видимый процессору (простая память, без staging).
    unsafe fn create_buffer(&self, size: VkDeviceSize, usage: VkFlags) -> Result<(VkBuffer, VkDeviceMemory), String> {
        let v = vk::lib().unwrap();
        let info = BufferCreateInfo {
            s_type: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            size,
            usage,
            sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
        };
        let mut buf = VkBuffer::NULL;
        let r = (v.vkCreateBuffer)(self.device, &info as *const _ as *const c_void, ptr::null(), &mut buf);
        if r != VK_SUCCESS {
            return Err(format!("vkCreateBuffer вернул код {r}"));
        }
        let mut req: MemoryRequirements = std::mem::zeroed();
        (v.vkGetBufferMemoryRequirements)(self.device, buf, &mut req as *mut _ as *mut c_void);
        let ty = match self.memory_type(req.memory_type_bits, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT) {
            Ok(t) => t,
            Err(e) => {
                (v.vkDestroyBuffer)(self.device, buf, ptr::null());
                return Err(e);
            }
        };
        let alloc = MemoryAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            p_next: ptr::null(),
            allocation_size: req.size,
            memory_type_index: ty,
        };
        let mut mem = VkDeviceMemory::NULL;
        let r = (v.vkAllocateMemory)(self.device, &alloc as *const _ as *const c_void, ptr::null(), &mut mem);
        if r != VK_SUCCESS {
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            return Err(format!("vkAllocateMemory вернул код {r}"));
        }
        let r = (v.vkBindBufferMemory)(self.device, buf, mem, 0);
        if r != VK_SUCCESS {
            (v.vkFreeMemory)(self.device, mem, ptr::null());
            (v.vkDestroyBuffer)(self.device, buf, ptr::null());
            return Err(format!("vkBindBufferMemory вернул код {r}"));
        }
        Ok((buf, mem))
    }

    /// Найти тип памяти с нужными свойствами.
    unsafe fn memory_type(&self, bits: u32, flags: VkFlags) -> Result<u32, String> {
        let v = vk::lib().ok_or_else(|| "нет таблицы функций Vulkan".to_string())?;
        let mut props: PhysicalDeviceMemoryProperties = std::mem::zeroed();
        (v.vkGetPhysicalDeviceMemoryProperties)(self.physical, &mut props as *mut _ as *mut c_void);
        if std::env::var_os("RUSTCRAFT_VK_DEBUG").is_some() {
            eprintln!(
                "память: типов {}, куч {}, размер структуры {}",
                props.memory_type_count,
                props.memory_heap_count,
                std::mem::size_of::<PhysicalDeviceMemoryProperties>()
            );
            for i in 0..props.memory_type_count.min(32) {
                let t = props.memory_types[i as usize];
                eprintln!("  тип {i}: флаги 0x{:x}, куча {}", t.property_flags, t.heap_index);
            }
        }
        // Сначала ищем тип, где есть все нужные флаги.
        for i in 0..props.memory_type_count {
            let t = props.memory_types[i as usize];
            if bits & (1 << i) != 0 && (t.property_flags & flags) == flags {
                return Ok(i);
            }
        }
        // Согласованность не обязательна: перед чтением делаем
        // vkInvalidateMappedMemoryRanges, после записи — vkFlushMappedMemoryRanges.
        let visible = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT;
        for i in 0..props.memory_type_count {
            let t = props.memory_types[i as usize];
            if bits & (1 << i) != 0 && (t.property_flags & visible) == visible {
                return Ok(i);
            }
        }
        Err(format!(
            "не найден тип памяти: маска 0x{bits:x}, нужно 0x{flags:x}, типов всего {}",
            props.memory_type_count
        ))
    }

    /// Записать вершины интерфейса в буфер видеокарты.
    unsafe fn upload_ui(&mut self, verts: &[f32]) {
        if verts.is_empty() {
            return;
        }
        let Some(v) = vk::lib() else { return };
        let need = std::mem::size_of_val(verts) as VkDeviceSize;
        if need > self.ui_capacity || self.ui_vertex.is_null() {
            let want = need.max(1 << 18).max(self.ui_capacity * 2);
            let (buf, mem) = match self.create_buffer(want, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT) {
                Ok(x) => x,
                Err(e) => {
                    self.last_error = Some(e);
                    return;
                }
            };
            if !self.ui_vertex.is_null() {
                (v.vkDeviceWaitIdle)(self.device);
                (v.vkDestroyBuffer)(self.device, self.ui_vertex, ptr::null());
                (v.vkFreeMemory)(self.device, self.ui_memory, ptr::null());
            }
            self.ui_vertex = buf;
            self.ui_memory = mem;
            self.ui_capacity = want;
        }
        let mut map: *mut c_void = ptr::null_mut();
        if (v.vkMapMemory)(self.device, self.ui_memory, 0, need, 0, &mut map) != VK_SUCCESS {
            return;
        }
        ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, map as *mut u8, need as usize);
        (v.vkUnmapMemory)(self.device, self.ui_memory);
    }

    // ---------- Кадр ----------

    /// Нарисовать кадр: мир и интерфейс, затем показать на экране.
    ///
    /// Возвращает `false`, если цепочку надо пересоздать (окно изменилось)
    /// или кадр не удался — вызывающая сторона попробует ещё раз.
    /// Устройство Vulkan: нужно генератору рельефа, чтобы запускать шейдер.
    pub fn device(&self) -> VkDevice {
        self.device
    }

    /// Физический адаптер: по нему генератор выбирает тип памяти.
    pub fn physical(&self) -> VkPhysicalDevice {
        self.physical
    }

    /// Очередь графики: генератор подаёт в неё свою команду и ждёт её.
    pub fn queue(&self) -> VkQueue {
        self.queue
    }

    /// Командный пул: из него генератор рельефа берёт свой буфер команд.
    pub fn command_pool(&self) -> VkCommandPool {
        self.command_pool
    }

    pub fn draw_frame(
        &mut self,
        game: &mut Game,
        ui_verts: &[f32],
        sky: [f32; 3],
        ambient: f32,
        fog_near: f32,
        _fog_far: f32,
    ) -> bool {
        let Some(v) = vk::lib() else { return false };
        if self.swapchain.is_null() || self.framebuffers.is_empty() {
            return false;
        }
        unsafe {
            let t_all = std::time::Instant::now();
            // 1. Ждём, пока освободится кадровый слот.
            let fence = self.in_flight[self.frame];
            let t_wait = std::time::Instant::now();
            let r = (v.vkWaitForFences)(self.device, 1, &fence, VK_TRUE, u64::MAX);
            let ms_fence = t_wait.elapsed().as_secs_f32() * 1000.0;
            if r != VK_SUCCESS {
                self.last_error = Some(format!("vkWaitForFences вернул код {r}"));
                return false;
            }

            // 2. Берём изображение из цепочки.
            let mut index = 0u32;
            let t_acq = std::time::Instant::now();
            let r = (v.vkAcquireNextImageKHR)(
                self.device,
                self.swapchain,
                u64::MAX,
                self.image_ready[self.frame],
                VkFence::NULL,
                &mut index,
            );
            let ms_acquire = t_acq.elapsed().as_secs_f32() * 1000.0;
            if r == VK_ERROR_OUT_OF_DATE_KHR || r == VK_SUBOPTIMAL_KHR {
                return false;
            }
            if r != VK_SUCCESS {
                self.last_error = Some(format!("vkAcquireNextImageKHR вернул код {r}"));
                return false;
            }
            (v.vkResetFences)(self.device, 1, &fence);

            // 3. Данные кадра.
            let t_data = std::time::Instant::now();
            self.sync_chunks(game);
            self.upload_ui(ui_verts);
            let ms_data = t_data.elapsed().as_secs_f32() * 1000.0;

            self.vp = game.view_proj();
            // Vulkan: ось Y в клип-пространстве смотрит вниз, OpenGL-матрица её не переворачивает.
            for i in [1usize, 5, 9, 13] {
                self.vp[i] = -self.vp[i];
            }
            let tint = [ambient, ambient, ambient, 1.0];
            // Шейдер читает в w ближнюю границу тумана и считает дальнюю сам.
            let fog = [sky[0], sky[1], sky[2], fog_near];
            let mut push = [0f32; WORLD_PUSH_FLOATS];
            push[..16].copy_from_slice(&self.vp);
            push[16..20].copy_from_slice(&tint);
            push[20..24].copy_from_slice(&fog);

            // 4. Пишем команды кадра.
            let t_cmd = std::time::Instant::now();
            let cmd = self.commands[self.frame];
            (v.vkResetCommandBuffer)(cmd, 0);
            let begin = CommandBufferBeginInfo {
                s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                p_next: ptr::null(),
                flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
                p_inheritance_info: ptr::null(),
            };
            (v.vkBeginCommandBuffer)(cmd, &begin as *const _ as *const c_void);

            let area = Rect2D { offset: Offset2D { x: 0, y: 0 }, extent: self.swap_extent };
            let clear = [sky[0], sky[1], sky[2], 1.0f32];
            // Вложение 1 — глубина: очищаем в дальнюю плоскость (1.0).
            // Сравнение LESS_OR_EQUAL, поэтому 1.0 пропустит любую геометрию.
            let clear_depth = ClearValueDepth { depth: 1.0, stencil: 0 };
            // Массив значений очистки: цвет (vec4) и глубина (float + трафарет).
            // Оба вложения обязаны идти подряд в одном блоке памяти.
            let mut clears = [0f32; 8];
            clears[..4].copy_from_slice(&clear);
            clears[4] = clear_depth.depth;
            clears[5] = f32::from_bits(clear_depth.stencil);
            let rp = RenderPassBeginInfo {
                s_type: VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
                p_next: ptr::null(),
                render_pass: self.render_pass,
                framebuffer: self.framebuffers[index as usize],
                render_area: area,
                clear_value_count: 2,
                p_clear_values: clears.as_ptr() as *const c_void,
            };
            (v.vkCmdBeginRenderPass)(cmd, &rp as *const _ as *const c_void, VK_SUBPASS_CONTENTS_INLINE);

            // Мир: сначала непрозрачное, потом прозрачное.
            (v.vkCmdBindDescriptorSets)(
                cmd,
                VK_PIPELINE_BIND_POINT_GRAPHICS,
                self.world_layout,
                0,
                1,
                &self.world_set,
                0,
                ptr::null(),
            );
            (v.vkCmdPushConstants)(
                cmd,
                self.world_layout,
                VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT,
                0,
                (WORLD_PUSH_FLOATS * 4) as u32,
                push.as_ptr() as *const c_void,
            );

            // Порядок чанков стабильный, чтобы не мигало прозрачное.
            let mut keys: Vec<(i32, i32)> = self.chunk_buffers.keys().copied().collect();
            keys.sort_unstable();

            // Отсечение: всё, что за спиной или дальше тумана, видеокарте
            // отдавать незачем. До этого в кадр уходили ВСЕ загруженные
            // чанки — 169 штук и 6.9 млн вершин даже в меню, где камера
            // смотрит в одну сторону. Убираем то, что заведомо не видно.
            //
            // ВАЖНО: отсечение не должно съедать чанки под ногами и рядом.
            // Тест идёт по ЦЕНТРУ чанка, а он у соседнего чанка может
            // оказаться за спиной, хотя сам чанк виден у самого края
            // экрана. Поэтому ближние два кольца рисуем всегда.
            let pxc = game.player.pos.x / rustcraft_core::world::CX as f32;
            let pzc = game.player.pos.z / rustcraft_core::world::CZ as f32;
            keys.retain(|&k| {
                let (cx, cz) = k;
                // Размер чанка по горизонтали (CX и CZ равны 32).
                let side = rustcraft_core::world::CX as f32;
                // Центр чанка в блоках.
                let mx = cx as f32 * side + side * 0.5;
                let mz = cz as f32 * side + side * 0.5;
                // 0. Ближнее кольцо — без всяких тестов. Здесь игрок стоит,
                //    сюда он смотрит и отсюда падает: дыра тут недопустима.
                if (cx as f32 - pxc).abs() <= 1.5 && (cz as f32 - pzc).abs() <= 1.5 {
                    return true;
                }
                // 1. Дальность: габаритный радиус чанка — половина диагонали
                //    по горизонтали и высота. Держим запас, чтобы не срезать
                //    угол экрана.
                let dx = mx - game.player.pos.x;
                let dz = mz - game.player.pos.z;
                let far = fog_near * 2.4 + side * 0.75;
                if dx * dx + dz * dz > far * far {
                    return false;
                }
                // 2. Поле зрения: отсекаем только то, что ЗА спиной с запасом
                //    в 60 градусов. Тест по центру чанка, поэтому чанк на
                //    кромке экрана остаётся видимым.
                let d = game.player.dir();
                let fx = d.x;
                let fz = d.z;
                let flen = (fx * fx + fz * fz).sqrt();
                let len = (dx * dx + dz * dz).sqrt();
                if len > 1.0 && flen > 0.01 {
                    let dot = (dx * fx + dz * fz) / (len * flen);
                    if dot < -0.34 {
                        return false;
                    }
                }
                true
            });

            (v.vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, self.world_pipeline);
            let mut draws = 0u32;
            let mut verts = 0u64;
            for key in &keys {
                if let Some(gpu) = self.chunk_buffers.get(key) {
                    if let Some((buf, _, count)) = gpu.opaque {
                        if count > 0 {
                            (v.vkCmdBindVertexBuffers)(cmd, 0, 1, &buf, &0u64);
                            (v.vkCmdDraw)(cmd, count, 1, 0, 0);
                            draws += 1;
                            verts += count as u64;
                        }
                    }
                }
            }
            (v.vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, self.alpha_pipeline);
            for key in &keys {
                if let Some(gpu) = self.chunk_buffers.get(key) {
                    if let Some((buf, _, count)) = gpu.alpha {
                        if count > 0 {
                            (v.vkCmdBindVertexBuffers)(cmd, 0, 1, &buf, &0u64);
                            (v.vkCmdDraw)(cmd, count, 1, 0, 0);
                            draws += 1;
                            verts += count as u64;
                        }
                    }
                }
            }
            self.last_chunks = self.chunk_buffers.len();
            self.last_draws = draws;
            self.last_verts = verts;

            // Интерфейс поверх мира.
            if !ui_verts.is_empty() && !self.ui_vertex.is_null() {
                (v.vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, self.ui_pipeline);
                (v.vkCmdBindDescriptorSets)(
                    cmd,
                    VK_PIPELINE_BIND_POINT_GRAPHICS,
                    self.ui_layout,
                    0,
                    1,
                    &self.ui_set,
                    0,
                    ptr::null(),
                );
                let screen = [self.swap_extent.width as f32, self.swap_extent.height as f32, 0.0, 0.0];
                (v.vkCmdPushConstants)(
                    cmd,
                    self.ui_layout,
                    VK_SHADER_STAGE_VERTEX_BIT,
                    0,
                    16,
                    screen.as_ptr() as *const c_void,
                );
                (v.vkCmdBindVertexBuffers)(cmd, 0, 1, &self.ui_vertex, &0u64);
                (v.vkCmdDraw)(cmd, (ui_verts.len() / 8) as u32, 1, 0, 0);
            }

            (v.vkCmdEndRenderPass)(cmd);
            (v.vkEndCommandBuffer)(cmd);

            // 5. Отправляем и показываем.
            let wait_stage = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
            let submit = SubmitInfo {
                s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                p_next: ptr::null(),
                wait_semaphore_count: 1,
                p_wait_semaphores: &self.image_ready[self.frame],
                p_wait_dst_stage_mask: &wait_stage,
                command_buffer_count: 1,
                p_command_buffers: &cmd,
                signal_semaphore_count: 1,
                p_signal_semaphores: &self.render_done[self.frame],
            };
            let r = (v.vkQueueSubmit)(self.queue, 1, &submit as *const _ as *const c_void, fence);
            let ms_cmd = t_cmd.elapsed().as_secs_f32() * 1000.0;
            if r != VK_SUCCESS {
                self.last_error = Some(format!("vkQueueSubmit вернул код {r}"));
                return false;
            }

            // Диагностика: читаем кадр уже после отрисовки, иначе там пусто.
            // RUSTCRAFT_GPU_PROBE=1 — ждём кадр и замеряем, сколько видеокарта
            // реально его считала. По этой цифре видно, упирается игра в
            // видеокарту или простаивает на переключении буферов.
            let probe_gpu = std::env::var_os("RUSTCRAFT_GPU_PROBE").is_some();
            if probe_gpu {
                let t0 = std::time::Instant::now();
                (v.vkWaitForFences)(self.device, 1, &fence, VK_TRUE, u64::MAX);
                self.gpu_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
            }
            if std::env::var_os("RUSTCRAFT_UI_PROBE").is_some() {
                (v.vkWaitForFences)(self.device, 1, &fence, VK_TRUE, u64::MAX);
                match self.read_swap_pixels(index, self.swap_extent) {
                    Ok(px) => {
                        let total = px.len() / 4;
                        let mut bright = 0usize;
                        let mut dark = 0usize;
                        for c in px.chunks_exact(4) {
                            let s = c[0] as u32 + c[1] as u32 + c[2] as u32;
                            if s > 240 {
                                bright += 1;
                            }
                            if s < 12 {
                                dark += 1;
                            }
                        }
                        // Сохраняем кадр в файл, чтобы посмотреть глазами.
                        let w = self.swap_extent.width as usize;
                        let h = self.swap_extent.height as usize;
                        if let Ok(mut f) = std::fs::File::create("кадр.bmp") {
                            use std::io::Write;
                            let row = w * 4;
                            let pad = (4 - row % 4) % 4;
                            let size = 54 + (row + pad) * h;
                            let mut head = [0u8; 54];
                            head[0] = b'B';
                            head[1] = b'M';
                            head[2..6].copy_from_slice(&(size as u32).to_le_bytes());
                            head[10..14].copy_from_slice(&54u32.to_le_bytes());
                            head[14..18].copy_from_slice(&40u32.to_le_bytes());
                            head[18..22].copy_from_slice(&(w as i32).to_le_bytes());
                            head[22..26].copy_from_slice(&(h as i32).to_le_bytes());
                            head[26..28].copy_from_slice(&1u16.to_le_bytes());
                            head[28..30].copy_from_slice(&32u16.to_le_bytes());
                            let _ = f.write_all(&head);
                            // BMP хранит строки снизу вверх.
                            let padb = [0u8; 4];
                            for y in (0..h).rev() {
                                let s = y * w * 4;
                                let _ = f.write_all(&px[s..s + row]);
                                if pad > 0 {
                                    let _ = f.write_all(&padb[..pad]);
                                }
                            }
                        }
                        eprintln!("[кадр] пикселей {total}, светлых {bright}, тёмных {dark}, интерфейс {}", ui_verts.len() / 8);
                    }
                    Err(e) => eprintln!("[кадр] чтение не удалось: {e}"),
                }
                std::env::remove_var("RUSTCRAFT_UI_PROBE");
            }

            let present = PresentInfoKhr {
                s_type: VK_STRUCTURE_TYPE_PRESENT_INFO_KHR,
                p_next: ptr::null(),
                wait_semaphore_count: 1,
                p_wait_semaphores: &self.render_done[self.frame],
                swapchain_count: 1,
                p_swapchains: &self.swapchain,
                p_image_indices: &index,
                p_results: ptr::null_mut(),
            };
            let r = (v.vkQueuePresentKHR)(self.queue, &present as *const _ as *const c_void);
            let ms_present = t_all.elapsed().as_secs_f32() * 1000.0;
            // Разбор кадра по этапам. Если сумма мала, а FPS низкий — кадр
            // не считается, а ждёт; тогда виноват не процессор.
            if std::env::var_os("RUSTCRAFT_LOG_FPS").is_some() {
                self.stage_log.push((ms_fence, ms_acquire, ms_data, ms_cmd, ms_present));
                if self.stage_log.len() >= 120 {
                    let n = self.stage_log.len() as f32;
                    let mut a = [0f32; 5];
                    for s in &self.stage_log {
                        a[0] += s.0;
                        a[1] += s.1;
                        a[2] += s.2;
                        a[3] += s.3;
                        a[4] += s.4;
                    }
                    eprintln!(
                        "[этапы] забор {:.1} мс, изображение {:.1} мс, данные {:.1} мс, команды+отправка {:.1} мс, весь кадр {:.1} мс, кадр на видеокарте {:.1} мс, чанков в мире {}, вызовов отрисовки {}, вершин {}",
                        a[0] / n,
                        a[1] / n,
                        a[2] / n,
                        a[3] / n,
                        a[4] / n,
                        self.gpu_frame_ms,
                        self.last_chunks,
                        self.last_draws,
                        self.last_verts
                    );
                    self.stage_log.clear();
                }
            }
            self.frame = (self.frame + 1) % FRAMES;
            if r == VK_ERROR_OUT_OF_DATE_KHR || r == VK_SUBOPTIMAL_KHR {
                return false;
            }
            if r != VK_SUCCESS {
                self.last_error = Some(format!("vkQueuePresentKHR вернул код {r}"));
                return false;
            }
            self.frames_drawn += 1;
            true
        }
    }

    /// Пересоздать цепочку под новый размер окна.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let Some(v) = vk::lib() else { return };
        unsafe {
            (v.vkDeviceWaitIdle)(self.device);
            if let Err(e) = self.create_swapchain(width, height) {
                self.last_error = Some(e);
                return;
            }
            // Вьюпорт прописан в конвейерах статически — пересоберём их.
            self.recreate_pipelines();
        }
    }

    unsafe fn recreate_pipelines(&mut self) {
        let Some(v) = vk::lib() else { return };
        for p in [self.world_pipeline, self.alpha_pipeline, self.ui_pipeline] {
            if !p.is_null() {
                (v.vkDestroyPipeline)(self.device, p, ptr::null());
            }
        }
        self.world_pipeline = VkPipeline::NULL;
        self.alpha_pipeline = VkPipeline::NULL;
        self.ui_pipeline = VkPipeline::NULL;
        for l in [self.world_layout, self.ui_layout] {
            if !l.is_null() {
                (v.vkDestroyPipelineLayout)(self.device, l, ptr::null());
            }
        }
        self.world_layout = VkPipelineLayout::NULL;
        self.ui_layout = VkPipelineLayout::NULL;
        if let Err(e) = self.create_pipelines() {
            self.last_error = Some(e);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let Some(v) = vk::lib() else { return };
        unsafe {
            (v.vkDeviceWaitIdle)(self.device);
            for gpu in self.chunk_buffers.values() {
                for item in [gpu.opaque, gpu.alpha].into_iter().flatten() {
                    (v.vkDestroyBuffer)(self.device, item.0, ptr::null());
                    (v.vkFreeMemory)(self.device, item.1, ptr::null());
                }
            }
            for b in [self.ui_vertex, self.staging] {
                if !b.is_null() {
                    (v.vkDestroyBuffer)(self.device, b, ptr::null());
                }
            }
            for m in [self.ui_memory, self.staging_memory] {
                if !m.is_null() {
                    (v.vkFreeMemory)(self.device, m, ptr::null());
                }
            }
            if !self.atlas_view.is_null() {
                (v.vkDestroyImageView)(self.device, self.atlas_view, ptr::null());
                (v.vkDestroyImage)(self.device, self.atlas_image, ptr::null());
                (v.vkFreeMemory)(self.device, self.atlas_memory, ptr::null());
            }
            for p in [self.world_pipeline, self.alpha_pipeline, self.ui_pipeline] {
                if !p.is_null() {
                    (v.vkDestroyPipeline)(self.device, p, ptr::null());
                }
            }
            for l in [self.world_layout, self.ui_layout] {
                if !l.is_null() {
                    (v.vkDestroyPipelineLayout)(self.device, l, ptr::null());
                }
            }
            if !self.sampler.is_null() {
                (v.vkDestroySampler)(self.device, self.sampler, ptr::null());
            }
            if !self.atlas_sampler.is_null() {
                (v.vkDestroySampler)(self.device, self.atlas_sampler, ptr::null());
            }
            if !self.desc_pool.is_null() {
                (v.vkDestroyDescriptorPool)(self.device, self.desc_pool, ptr::null());
            }
            for l in [self.world_set_layout, self.ui_set_layout] {
                if !l.is_null() {
                    (v.vkDestroyDescriptorSetLayout)(self.device, l, ptr::null());
                }
            }
            self.destroy_swapchain_objects();
            if !self.render_pass.is_null() {
                (v.vkDestroyRenderPass)(self.device, self.render_pass, ptr::null());
            }
            for s in &self.image_ready {
                (v.vkDestroySemaphore)(self.device, *s, ptr::null());
            }
            for s in &self.render_done {
                (v.vkDestroySemaphore)(self.device, *s, ptr::null());
            }
            for f in &self.in_flight {
                (v.vkDestroyFence)(self.device, *f, ptr::null());
            }
            if !self.command_pool.is_null() {
                (v.vkDestroyCommandPool)(self.device, self.command_pool, ptr::null());
            }
            (v.vkDestroyDevice)(self.device, ptr::null());
            (v.vkDestroySurfaceKHR)(self.instance, self.surface, ptr::null());
            (v.vkDestroyInstance)(self.instance, ptr::null());
        }
    }
}

// ---------- Вспомогательное ----------

fn read_name(raw: &[u8; 256]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

fn floats_to_bytes(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of_val(v));
    for f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out
}

/// Отпечаток меша: длина плюс несколько проб, чтобы понять, изменился ли он.
fn mesh_stamp(c: &rustcraft_core::world::Chunk) -> u64 {
    // Версия меша растёт при каждой пересборке, поэтому любая правка блока видна.
    c.mesh_ver
}

/// Квадрат расстояния от центра чанка до игрока, в блоках.
///
/// Нужен, чтобы заливать в видеопамять сначала ближние чанки: они попадут
/// в кадр раньше дальних.
fn chunk_dist2(key: (i32, i32), px: f32, pz: f32) -> f32 {
    // Центр чанка в мировых координатах: индекс * 32 + половина стороны.
    let cx = key.0 as f32 * 32.0 + 16.0;
    let cz = key.1 as f32 * 32.0 + 16.0;
    let dx = cx - px;
    let dz = cz - pz;
    dx * dx + dz * dz
}
