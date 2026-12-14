//! Vulkan через чистый FFI: загрузка `vulkan-1.dll`, экземпляр, устройство,
//! swapchain, конвейеры и запись команд.
//!
//! Крейт `ash` не используем: у проекта правило «без внешних крейтов»,
//! а нужная часть Vulkan API — это несколько десятков функций.

use std::ffi::c_void;
use std::sync::OnceLock;

// ============ Базовые типы ============

pub type VkBool32 = u32;
pub type VkFlags = u32;
pub type VkDeviceSize = u64;
pub type VkResult = i32;
pub type VkStructureType = i32;

pub const VK_SUCCESS: VkResult = 0;
pub const VK_NOT_READY: VkResult = 1;
pub const VK_INCOMPLETE: VkResult = 5;
pub const VK_SUBOPTIMAL_KHR: VkResult = 1000001003;

pub const VK_TRUE: VkBool32 = 1;

macro_rules! handle {
    ($name:ident) => {
        #[repr(transparent)]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub struct $name(pub u64);
        impl $name {
            pub const NULL: $name = $name(0);
            pub fn is_null(self) -> bool {
                self.0 == 0
            }
        }
    };
}

handle!(VkInstance);
handle!(VkPhysicalDevice);
handle!(VkDevice);
handle!(VkQueue);
handle!(VkCommandBuffer);
handle!(VkSemaphore);
handle!(VkFence);
handle!(VkSurfaceKHR);
handle!(VkSwapchainKHR);
handle!(VkImage);
handle!(VkImageView);
handle!(VkBuffer);
handle!(VkDeviceMemory);
handle!(VkShaderModule);
handle!(VkPipelineLayout);
handle!(VkPipeline);
handle!(VkRenderPass);
handle!(VkFramebuffer);
handle!(VkDescriptorSetLayout);
handle!(VkDescriptorPool);
handle!(VkDescriptorSet);
handle!(VkSampler);
handle!(VkCommandPool);
handle!(VkPipelineCache);

/// Непрозрачный указатель на структуру Vulkan.
pub type StructPtr = *const c_void;

/// Соглашение о вызовах: на Windows Vulkan — stdcall, на Linux — обычное.
#[cfg(target_os = "windows")]
macro_rules! vkfn {
    ($(fn $name:ident($($arg:ident : $t:ty),* $(,)?) $(-> $r:ty)?;)*) => {
        pub struct Vk {
            $(pub $name: unsafe extern "system" fn($($t),*) $(-> $r)?,)*
        }
    };
}

#[cfg(not(target_os = "windows"))]
macro_rules! vkfn {
    ($(fn $name:ident($($arg:ident : $t:ty),* $(,)?) $(-> $r:ty)?;)*) => {
        pub struct Vk {
            $(pub $name: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
        }
    };
}

vkfn! {
    fn vkGetInstanceProcAddr(instance: VkInstance, name: *const u8) -> *const c_void;
    fn vkEnumerateInstanceLayerProperties(count: *mut u32, props: *mut c_void) -> VkResult;
    fn vkGetDeviceProcAddr(device: VkDevice, name: *const u8) -> *const c_void;

    fn vkCreateInstance(create_info: *const c_void, alloc: *const c_void, out: *mut VkInstance) -> VkResult;
    fn vkDestroyInstance(instance: VkInstance, alloc: *const c_void);
    fn vkEnumeratePhysicalDevices(instance: VkInstance, count: *mut u32, devices: *mut VkPhysicalDevice) -> VkResult;
    fn vkGetPhysicalDeviceProperties(dev: VkPhysicalDevice, props: *mut c_void);
    fn vkGetPhysicalDeviceMemoryProperties(dev: VkPhysicalDevice, props: *mut c_void);
    fn vkGetPhysicalDeviceFormatProperties(dev: VkPhysicalDevice, format: i32, props: *mut c_void);
    fn vkGetPhysicalDeviceQueueFamilyProperties(dev: VkPhysicalDevice, count: *mut u32, props: *mut c_void);
    fn vkCreateDevice(dev: VkPhysicalDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkDevice) -> VkResult;
    fn vkDestroyDevice(dev: VkDevice, alloc: *const c_void);
    fn vkGetDeviceQueue(dev: VkDevice, family: u32, index: u32, out: *mut VkQueue);
    fn vkDeviceWaitIdle(dev: VkDevice) -> VkResult;
    fn vkGetPhysicalDeviceSurfaceSupportKHR(dev: VkPhysicalDevice, family: u32, surface: VkSurfaceKHR, out: *mut VkBool32) -> VkResult;
    fn vkGetPhysicalDeviceSurfaceCapabilitiesKHR(dev: VkPhysicalDevice, surface: VkSurfaceKHR, out: *mut c_void) -> VkResult;
    fn vkGetPhysicalDeviceSurfaceFormatsKHR(dev: VkPhysicalDevice, surface: VkSurfaceKHR, count: *mut u32, out: *mut c_void) -> VkResult;
    fn vkGetPhysicalDeviceSurfacePresentModesKHR(dev: VkPhysicalDevice, surface: VkSurfaceKHR, count: *mut u32, out: *mut c_void) -> VkResult;
    fn vkCreateWin32SurfaceKHR(instance: VkInstance, create_info: *const c_void, alloc: *const c_void, out: *mut VkSurfaceKHR) -> VkResult;
    fn vkDestroySurfaceKHR(instance: VkInstance, surface: VkSurfaceKHR, alloc: *const c_void);
    fn vkCreateSwapchainKHR(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkSwapchainKHR) -> VkResult;
    fn vkDestroySwapchainKHR(dev: VkDevice, swap: VkSwapchainKHR, alloc: *const c_void);
    fn vkGetSwapchainImagesKHR(dev: VkDevice, swap: VkSwapchainKHR, count: *mut u32, out: *mut VkImage) -> VkResult;
    fn vkAcquireNextImageKHR(dev: VkDevice, swap: VkSwapchainKHR, timeout: u64, sem: VkSemaphore, fence: VkFence, index: *mut u32) -> VkResult;
    fn vkQueueSubmit(queue: VkQueue, count: u32, submits: *const c_void, fence: VkFence) -> VkResult;
    fn vkQueueWaitIdle(queue: VkQueue) -> VkResult;
    fn vkQueuePresentKHR(queue: VkQueue, present: *const c_void) -> VkResult;
    fn vkCreateImageView(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkImageView) -> VkResult;
    fn vkDestroyImageView(dev: VkDevice, view: VkImageView, alloc: *const c_void);
    fn vkCreateRenderPass(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkRenderPass) -> VkResult;
    fn vkDestroyRenderPass(dev: VkDevice, pass: VkRenderPass, alloc: *const c_void);
    fn vkCreateFramebuffer(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkFramebuffer) -> VkResult;
    fn vkDestroyFramebuffer(dev: VkDevice, fb: VkFramebuffer, alloc: *const c_void);
    fn vkCreateShaderModule(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkShaderModule) -> VkResult;
    fn vkDestroyShaderModule(dev: VkDevice, module: VkShaderModule, alloc: *const c_void);
    fn vkCreatePipelineLayout(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkPipelineLayout) -> VkResult;
    fn vkDestroyPipelineLayout(dev: VkDevice, layout: VkPipelineLayout, alloc: *const c_void);
    fn vkCreateGraphicsPipelines(dev: VkDevice, cache: VkPipelineCache, count: u32, create_infos: *const c_void, alloc: *const c_void, out: *mut VkPipeline) -> VkResult;
    fn vkDestroyPipeline(dev: VkDevice, pipeline: VkPipeline, alloc: *const c_void);
    fn vkCreateBuffer(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkBuffer) -> VkResult;
    fn vkDestroyBuffer(dev: VkDevice, buffer: VkBuffer, alloc: *const c_void);
    fn vkGetBufferMemoryRequirements(dev: VkDevice, buffer: VkBuffer, out: *mut c_void);
    fn vkAllocateMemory(dev: VkDevice, alloc_info: *const c_void, host: *const c_void, out: *mut VkDeviceMemory) -> VkResult;
    fn vkFreeMemory(dev: VkDevice, memory: VkDeviceMemory, host: *const c_void);
    fn vkBindBufferMemory(dev: VkDevice, buffer: VkBuffer, memory: VkDeviceMemory, offset: VkDeviceSize) -> VkResult;
    fn vkMapMemory(dev: VkDevice, memory: VkDeviceMemory, offset: VkDeviceSize, size: VkDeviceSize, flags: VkFlags, out: *mut *mut c_void) -> VkResult;
    fn vkUnmapMemory(dev: VkDevice, memory: VkDeviceMemory);
    fn vkCreateImage(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkImage) -> VkResult;
    fn vkDestroyImage(dev: VkDevice, image: VkImage, alloc: *const c_void);
    fn vkGetImageMemoryRequirements(dev: VkDevice, image: VkImage, out: *mut c_void);
    fn vkBindImageMemory(dev: VkDevice, image: VkImage, memory: VkDeviceMemory, offset: VkDeviceSize) -> VkResult;
    fn vkCreateSampler(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkSampler) -> VkResult;
    fn vkDestroySampler(dev: VkDevice, sampler: VkSampler, alloc: *const c_void);
    fn vkCreateDescriptorSetLayout(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkDescriptorSetLayout) -> VkResult;
    fn vkDestroyDescriptorSetLayout(dev: VkDevice, layout: VkDescriptorSetLayout, alloc: *const c_void);
    fn vkCreateDescriptorPool(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkDescriptorPool) -> VkResult;
    fn vkDestroyDescriptorPool(dev: VkDevice, pool: VkDescriptorPool, alloc: *const c_void);
    fn vkAllocateDescriptorSets(dev: VkDevice, alloc_info: *const c_void, out: *mut VkDescriptorSet) -> VkResult;
    fn vkUpdateDescriptorSets(dev: VkDevice, writes: u32, writes_ptr: *const c_void, copies: u32, copies_ptr: *const c_void);
    fn vkCreateCommandPool(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkCommandPool) -> VkResult;
    fn vkDestroyCommandPool(dev: VkDevice, pool: VkCommandPool, alloc: *const c_void);
    fn vkAllocateCommandBuffers(dev: VkDevice, alloc_info: *const c_void, out: *mut VkCommandBuffer) -> VkResult;
    fn vkFreeCommandBuffers(dev: VkDevice, pool: VkCommandPool, count: u32, cmds: *const VkCommandBuffer);
    fn vkBeginCommandBuffer(cmd: VkCommandBuffer, begin: *const c_void) -> VkResult;
    fn vkEndCommandBuffer(cmd: VkCommandBuffer) -> VkResult;
    fn vkResetCommandBuffer(cmd: VkCommandBuffer, flags: VkFlags) -> VkResult;
    fn vkCmdBeginRenderPass(cmd: VkCommandBuffer, begin: *const c_void, contents: i32);
    fn vkCmdEndRenderPass(cmd: VkCommandBuffer);
    fn vkCmdBindPipeline(cmd: VkCommandBuffer, bind: i32, pipeline: VkPipeline);
    fn vkCmdBindDescriptorSets(cmd: VkCommandBuffer, bind: i32, layout: VkPipelineLayout, first: u32, count: u32, sets: *const VkDescriptorSet, dynamic: u32, dynamic_ptr: *const u32);
    fn vkCmdBindVertexBuffers(cmd: VkCommandBuffer, first: u32, count: u32, buffers: *const VkBuffer, offsets: *const VkDeviceSize);
    fn vkCmdPushConstants(cmd: VkCommandBuffer, layout: VkPipelineLayout, stages: VkFlags, offset: u32, size: u32, data: *const c_void);
    fn vkCmdDraw(cmd: VkCommandBuffer, vertices: u32, instances: u32, first_vertex: u32, first_instance: u32);
    fn vkCmdCopyBuffer(cmd: VkCommandBuffer, src: VkBuffer, dst: VkBuffer, regions: u32, regions_ptr: *const c_void);
    fn vkCmdCopyBufferToImage(cmd: VkCommandBuffer, src: VkBuffer, dst: VkImage, layout: i32, regions: u32, regions_ptr: *const c_void);
    fn vkCmdPipelineBarrier(cmd: VkCommandBuffer, src_stage: VkFlags, dst_stage: VkFlags, flags: VkFlags, mem_count: u32, mems: *const c_void, buf_count: u32, bufs: *const c_void, img_count: u32, imgs: *const c_void);
    fn vkCmdClearColorImage(cmd: VkCommandBuffer, image: VkImage, layout: i32, color: *const c_void, range_count: u32, ranges: *const c_void);
    fn vkCmdCopyImageToBuffer(cmd: VkCommandBuffer, src: VkImage, src_layout: i32, dst: VkBuffer, regions: u32, regions_ptr: *const c_void);
    fn vkCreateSemaphore(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkSemaphore) -> VkResult;
    fn vkDestroySemaphore(dev: VkDevice, sem: VkSemaphore, alloc: *const c_void);
    fn vkCreateFence(dev: VkDevice, create_info: *const c_void, alloc: *const c_void, out: *mut VkFence) -> VkResult;
    fn vkDestroyFence(dev: VkDevice, fence: VkFence, alloc: *const c_void);
    fn vkWaitForFences(dev: VkDevice, count: u32, fences: *const VkFence, wait_all: VkBool32, timeout: u64) -> VkResult;
    fn vkResetFences(dev: VkDevice, count: u32, fences: *const VkFence) -> VkResult;
    fn vkGetImageSubresourceLayout(dev: VkDevice, image: VkImage, range: *const c_void, layout: *mut c_void);
    // Вычислительный конвейер: расчёт рельефа на видеокарте.
    fn vkCreateComputePipelines(dev: VkDevice, cache: VkPipelineCache, count: u32, infos: *const c_void, alloc: *const c_void, out: *mut VkPipeline) -> VkResult;
    fn vkCmdDispatch(cmd: VkCommandBuffer, x: u32, y: u32, z: u32);
    fn vkCmdDispatchIndirect(cmd: VkCommandBuffer, buf: VkBuffer, offset: u64);
    fn vkCmdFillBuffer(cmd: VkCommandBuffer, buf: VkBuffer, offset: u64, size: u64, data: u32);
}

// ============ Загрузка библиотеки ============

#[cfg(target_os = "windows")]
mod loader {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    /// Ищет `vulkan-1.dll` рядом с игрой, а затем — в системных путях.
    pub fn load_library() -> Option<*mut c_void> {
        let mut names: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                names.push(dir.join("vulkan-1.dll"));
            }
        }
        names.push(std::path::PathBuf::from("vulkan-1.dll"));
        for n in names {
            let wide: Vec<u16> = n.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let h = LoadLibraryW(wide.as_ptr());
                if !h.is_null() {
                    return Some(h);
                }
            }
        }
        None
    }

    pub unsafe fn symbol(module: *mut c_void, name: &str) -> *const c_void {
        let Ok(c) = std::ffi::CString::new(name) else {
            return std::ptr::null();
        };
        GetProcAddress(module, c.as_ptr() as *const u8)
    }
}

#[cfg(not(target_os = "windows"))]
mod loader {
    use std::ffi::c_void;

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(name: *const i8, flags: i32) -> *mut c_void;
        fn dlsym(module: *mut c_void, name: *const i8) -> *const c_void;
    }
    const RTLD_NOW: i32 = 2;

    pub fn load_library() -> Option<*mut c_void> {
        for name in ["libvulkan.so.1\0", "libvulkan.so\0"] {
            unsafe {
                let h = dlopen(name.as_ptr() as *const i8, RTLD_NOW);
                if !h.is_null() {
                    return Some(h);
                }
            }
        }
        None
    }

    pub unsafe fn symbol(module: *mut c_void, name: &str) -> *const c_void {
        let c = std::ffi::CString::new(name).ok()?;
        dlsym(module, c.as_ptr() as *const i8)
    }
}

static VK: OnceLock<Option<Vk>> = OnceLock::new();
static VK_MODULE: OnceLock<Option<usize>> = OnceLock::new();

/// Найти функцию напрямую в `vulkan-1.dll` — для вызовов, которых нет
/// в основной таблице (например, `vkGetPhysicalDeviceMemoryProperties`).
pub fn raw_symbol(name: &str) -> Option<*const c_void> {
    let module = (*VK_MODULE.get_or_init(|| unsafe { loader::load_library().map(|p| p as usize) }))? as *mut c_void;
    if module.is_null() {
        return None;
    }
    unsafe {
        let p = loader::symbol(module, name);
        if p.is_null() {
            None
        } else {
            Some(p)
        }
    }
}

/// Загруженные функции Vulkan. `None`, если `vulkan-1.dll` не найден
/// или в нём нет базовых функций.
pub fn lib() -> Option<&'static Vk> {
    VK.get_or_init(|| unsafe {
        let module = loader::load_library()?;
        macro_rules! sym {
            ($name:ident) => {
                match loader::symbol(module, stringify!($name)) {
                    p if !p.is_null() => std::mem::transmute::<*const c_void, _>(p),
                    _ => return None,
                }
            };
        }
        Some(Vk {
            vkGetInstanceProcAddr: sym!(vkGetInstanceProcAddr),
            vkEnumerateInstanceLayerProperties: sym!(vkEnumerateInstanceLayerProperties),
            vkGetDeviceProcAddr: sym!(vkGetDeviceProcAddr),
            vkCreateInstance: sym!(vkCreateInstance),
            vkDestroyInstance: sym!(vkDestroyInstance),
            vkEnumeratePhysicalDevices: sym!(vkEnumeratePhysicalDevices),
            vkGetPhysicalDeviceProperties: sym!(vkGetPhysicalDeviceProperties),
            vkGetPhysicalDeviceMemoryProperties: sym!(vkGetPhysicalDeviceMemoryProperties),
            vkGetPhysicalDeviceFormatProperties: sym!(vkGetPhysicalDeviceFormatProperties),
            vkGetPhysicalDeviceQueueFamilyProperties: sym!(vkGetPhysicalDeviceQueueFamilyProperties),
            vkCreateDevice: sym!(vkCreateDevice),
            vkDestroyDevice: sym!(vkDestroyDevice),
            vkGetDeviceQueue: sym!(vkGetDeviceQueue),
            vkDeviceWaitIdle: sym!(vkDeviceWaitIdle),
            vkGetPhysicalDeviceSurfaceSupportKHR: sym!(vkGetPhysicalDeviceSurfaceSupportKHR),
            vkGetPhysicalDeviceSurfaceCapabilitiesKHR: sym!(vkGetPhysicalDeviceSurfaceCapabilitiesKHR),
            vkGetPhysicalDeviceSurfaceFormatsKHR: sym!(vkGetPhysicalDeviceSurfaceFormatsKHR),
            vkGetPhysicalDeviceSurfacePresentModesKHR: sym!(vkGetPhysicalDeviceSurfacePresentModesKHR),
            vkCreateWin32SurfaceKHR: sym!(vkCreateWin32SurfaceKHR),
            vkDestroySurfaceKHR: sym!(vkDestroySurfaceKHR),
            vkCreateSwapchainKHR: sym!(vkCreateSwapchainKHR),
            vkDestroySwapchainKHR: sym!(vkDestroySwapchainKHR),
            vkGetSwapchainImagesKHR: sym!(vkGetSwapchainImagesKHR),
            vkAcquireNextImageKHR: sym!(vkAcquireNextImageKHR),
            vkQueueSubmit: sym!(vkQueueSubmit),
            vkQueueWaitIdle: sym!(vkQueueWaitIdle),
            vkQueuePresentKHR: sym!(vkQueuePresentKHR),
            vkCreateImageView: sym!(vkCreateImageView),
            vkDestroyImageView: sym!(vkDestroyImageView),
            vkCreateRenderPass: sym!(vkCreateRenderPass),
            vkDestroyRenderPass: sym!(vkDestroyRenderPass),
            vkCreateFramebuffer: sym!(vkCreateFramebuffer),
            vkDestroyFramebuffer: sym!(vkDestroyFramebuffer),
            vkCreateShaderModule: sym!(vkCreateShaderModule),
            vkDestroyShaderModule: sym!(vkDestroyShaderModule),
            vkCreatePipelineLayout: sym!(vkCreatePipelineLayout),
            vkDestroyPipelineLayout: sym!(vkDestroyPipelineLayout),
            vkCreateGraphicsPipelines: sym!(vkCreateGraphicsPipelines),
            vkDestroyPipeline: sym!(vkDestroyPipeline),
            vkCreateBuffer: sym!(vkCreateBuffer),
            vkDestroyBuffer: sym!(vkDestroyBuffer),
            vkGetBufferMemoryRequirements: sym!(vkGetBufferMemoryRequirements),
            vkAllocateMemory: sym!(vkAllocateMemory),
            vkFreeMemory: sym!(vkFreeMemory),
            vkBindBufferMemory: sym!(vkBindBufferMemory),
            vkMapMemory: sym!(vkMapMemory),
            vkUnmapMemory: sym!(vkUnmapMemory),
            vkCreateImage: sym!(vkCreateImage),
            vkDestroyImage: sym!(vkDestroyImage),
            vkGetImageMemoryRequirements: sym!(vkGetImageMemoryRequirements),
            vkBindImageMemory: sym!(vkBindImageMemory),
            vkCreateSampler: sym!(vkCreateSampler),
            vkDestroySampler: sym!(vkDestroySampler),
            vkCreateDescriptorSetLayout: sym!(vkCreateDescriptorSetLayout),
            vkDestroyDescriptorSetLayout: sym!(vkDestroyDescriptorSetLayout),
            vkCreateDescriptorPool: sym!(vkCreateDescriptorPool),
            vkDestroyDescriptorPool: sym!(vkDestroyDescriptorPool),
            vkAllocateDescriptorSets: sym!(vkAllocateDescriptorSets),
            vkUpdateDescriptorSets: sym!(vkUpdateDescriptorSets),
            vkCreateCommandPool: sym!(vkCreateCommandPool),
            vkDestroyCommandPool: sym!(vkDestroyCommandPool),
            vkAllocateCommandBuffers: sym!(vkAllocateCommandBuffers),
            vkFreeCommandBuffers: sym!(vkFreeCommandBuffers),
            vkBeginCommandBuffer: sym!(vkBeginCommandBuffer),
            vkEndCommandBuffer: sym!(vkEndCommandBuffer),
            vkResetCommandBuffer: sym!(vkResetCommandBuffer),
            vkCmdBeginRenderPass: sym!(vkCmdBeginRenderPass),
            vkCmdEndRenderPass: sym!(vkCmdEndRenderPass),
            vkCmdBindPipeline: sym!(vkCmdBindPipeline),
            vkCmdBindDescriptorSets: sym!(vkCmdBindDescriptorSets),
            vkCmdBindVertexBuffers: sym!(vkCmdBindVertexBuffers),
            vkCmdPushConstants: sym!(vkCmdPushConstants),
            vkCmdDraw: sym!(vkCmdDraw),
            vkCmdCopyBuffer: sym!(vkCmdCopyBuffer),
            vkCmdCopyBufferToImage: sym!(vkCmdCopyBufferToImage),
            vkCmdPipelineBarrier: sym!(vkCmdPipelineBarrier),
            vkCmdClearColorImage: sym!(vkCmdClearColorImage),
            vkCmdCopyImageToBuffer: sym!(vkCmdCopyImageToBuffer),
            vkCreateSemaphore: sym!(vkCreateSemaphore),
            vkDestroySemaphore: sym!(vkDestroySemaphore),
    vkCreateFence: sym!(vkCreateFence),
    vkCreateComputePipelines: sym!(vkCreateComputePipelines),
    vkCmdDispatch: sym!(vkCmdDispatch),
    vkCmdDispatchIndirect: sym!(vkCmdDispatchIndirect),
    vkCmdFillBuffer: sym!(vkCmdFillBuffer),
            vkDestroyFence: sym!(vkDestroyFence),
            vkWaitForFences: sym!(vkWaitForFences),
            vkResetFences: sym!(vkResetFences),
            vkGetImageSubresourceLayout: sym!(vkGetImageSubresourceLayout),
        })
    })
    .as_ref()
}

// ============ Константы ============

pub const VK_STRUCTURE_TYPE_APPLICATION_INFO: i32 = 0;
pub const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: i32 = 1;
pub const VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR: i32 = 1000009000;
pub const VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR: i32 = 1000001000;
pub const VK_STRUCTURE_TYPE_PRESENT_INFO_KHR: i32 = 1000001001;
pub const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: i32 = 3;
pub const VK_STRUCTURE_TYPE_SUBMIT_INFO: i32 = 4;
pub const VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: i32 = 15;
pub const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: i32 = 16;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: i32 = 18;
pub const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO: i32 = 19;
pub const VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO: i32 = 20;
pub const VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO: i32 = 22;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO: i32 = 23;
pub const VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO: i32 = 24;
pub const VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO: i32 = 25;
pub const VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO: i32 = 26;
pub const VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO: i32 = 28;
pub const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: i32 = 30;
pub const VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO: i32 = 31;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: i32 = 32;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: i32 = 33;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: i32 = 34;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: i32 = 35;
pub const VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO: i32 = 37;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO: i32 = 38;
pub const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: i32 = 39;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: i32 = 40;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: i32 = 42;
pub const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: i32 = 5;
pub const VK_STRUCTURE_TYPE_FENCE_CREATE_INFO: i32 = 8;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: i32 = 9;
pub const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: i32 = 12;
pub const VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO: i32 = 14;
pub const VK_STRUCTURE_TYPE_SUBMIT_INFO_KHR: i32 = 4;

pub const VK_QUEUE_GRAPHICS_BIT: u32 = 0x0000_0001;
pub const VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR: u32 = 0x0000_0001;

pub const VK_IMAGE_TYPE_2D: i32 = 1;
pub const VK_IMAGE_TILING_OPTIMAL: i32 = 0;
pub const VK_IMAGE_TILING_LINEAR: i32 = 1;
pub const VK_IMAGE_USAGE_SAMPLED_BIT: u32 = 0x0000_0004;
pub const VK_IMAGE_USAGE_TRANSFER_DST_BIT: u32 = 0x0000_0002;
pub const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: u32 = 0x0000_0010;
pub const VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 0x0000_0020;
pub const VK_IMAGE_LAYOUT_UNDEFINED: i32 = 0;
pub const VK_IMAGE_LAYOUT_PREINITIALIZED: i32 = 8;
pub const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: i32 = 2;
pub const VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: i32 = 5;
pub const VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: i32 = 6;
pub const VK_IMAGE_LAYOUT_GENERAL: i32 = 1;
pub const VK_IMAGE_LAYOUT_PRESENT_SRC_KHR: i32 = 1000001002;
pub const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: i32 = 7;
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: i32 = 3;
pub const VK_SHARING_MODE_EXCLUSIVE: i32 = 0;
pub const VK_IMAGE_VIEW_TYPE_2D: i32 = 1;
pub const VK_COMPONENT_SWIZZLE_IDENTITY: i32 = 0;
pub const VK_IMAGE_ASPECT_COLOR_BIT: u32 = 0x1;
pub const VK_IMAGE_ASPECT_DEPTH_BIT: u32 = 0x2;

pub const VK_SAMPLE_COUNT_1_BIT: u32 = 1;
pub const VK_FILTER_NEAREST: i32 = 0;
pub const VK_SAMPLER_MIPMAP_MODE_NEAREST: i32 = 0;
pub const VK_SAMPLER_ADDRESS_MODE_REPEAT: i32 = 0;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: i32 = 2;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK: i32 = 2;

pub const VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: i32 = 1;
pub const VK_SHADER_STAGE_VERTEX_BIT: u32 = 0x0000_0001;
pub const VK_SHADER_STAGE_FRAGMENT_BIT: u32 = 0x0000_0010;
pub const VK_SHADER_STAGE_ALL_GRAPHICS: u32 = 0x0000_001F;

pub const VK_VERTEX_INPUT_RATE_VERTEX: i32 = 0;
pub const VK_FORMAT_R32G32B32_SFLOAT: i32 = 106;
pub const VK_FORMAT_R32G32_SFLOAT: i32 = 103;
pub const VK_FORMAT_R32G32B32A32_SFLOAT: i32 = 109;
pub const VK_FORMAT_B8G8R8A8_SRGB: i32 = 50;
pub const VK_FORMAT_B8G8R8A8_UNORM: i32 = 44;
pub const VK_FORMAT_R8G8B8A8_SRGB: i32 = 43;
pub const VK_FORMAT_R8G8B8A8_UNORM: i32 = 37;
pub const VK_FORMAT_R8G8B8A8_UNORM_ALIAS: i32 = 37;
/// Формат буфера глубины: 32 бита float, без трафарета.
pub const VK_FORMAT_D32_SFLOAT: i32 = 126;

pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: i32 = 3;
pub const VK_POLYGON_MODE_FILL: i32 = 0;
pub const VK_CULL_MODE_NONE: u32 = 0;
pub const VK_CULL_MODE_FRONT_BIT: u32 = 1;
pub const VK_CULL_MODE_BACK_BIT: u32 = 2;
pub const VK_FRONT_FACE_COUNTER_CLOCKWISE: i32 = 0;
pub const VK_FRONT_FACE_CLOCKWISE: i32 = 1;

pub const VK_COMPARE_OP_NEVER: i32 = 0;
pub const VK_COMPARE_OP_LESS: i32 = 1;
pub const VK_COMPARE_OP_LESS_OR_EQUAL: i32 = 3;

pub const VK_BLEND_FACTOR_ZERO: i32 = 0;
pub const VK_BLEND_FACTOR_ONE: i32 = 1;
pub const VK_BLEND_FACTOR_SRC_ALPHA: i32 = 6;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: i32 = 7;
pub const VK_BLEND_OP_ADD: i32 = 0;
pub const VK_COLOR_COMPONENT_R_BIT: u32 = 1;
pub const VK_COLOR_COMPONENT_G_BIT: u32 = 2;
pub const VK_COLOR_COMPONENT_B_BIT: u32 = 4;
pub const VK_COLOR_COMPONENT_A_BIT: u32 = 8;

pub const VK_ATTACHMENT_LOAD_OP_LOAD: i32 = 0;
pub const VK_ATTACHMENT_LOAD_OP_CLEAR: i32 = 1;
pub const VK_ATTACHMENT_LOAD_OP_DONT_CARE: i32 = 2;
pub const VK_ATTACHMENT_STORE_OP_STORE: i32 = 0;
pub const VK_ATTACHMENT_STORE_OP_DONT_CARE: i32 = 1;
pub const VK_IMAGE_LAYOUT_UNDEFINED_OPT: i32 = 0;

pub const VK_PIPELINE_BIND_POINT_GRAPHICS: i32 = 0;
pub const VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT: u32 = 0x0000_0400;
pub const VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 0x0000_0001;
pub const VK_PIPELINE_STAGE_TRANSFER_BIT: u32 = 0x0000_1000;
pub const VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT: u32 = 0x0000_0080;
pub const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: u32 = 0x0001_0000;
pub const VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT: u32 = 0x0000_0100;
pub const VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT: u32 = 0x0000_0200;

pub const VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0100;
pub const VK_ACCESS_TRANSFER_WRITE_BIT: u32 = 0x0000_1000;
pub const VK_ACCESS_TRANSFER_READ_BIT: u32 = 0x0000_0800;
pub const VK_ACCESS_SHADER_READ_BIT: u32 = 0x0000_0020;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT: u32 = 0x0000_0020;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0040;

pub const VK_COMMAND_BUFFER_LEVEL_PRIMARY: i32 = 0;
pub const VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: u32 = 0x1;
pub const VK_COMMAND_BUFFER_USAGE_SIMULTANEOUS_USE_BIT: u32 = 0x4;
pub const VK_COMMAND_POOL_CREATE_TRANSIENT_BIT: u32 = 0x1;
pub const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 0x2;
pub const VK_SUBPASS_EXTERNAL: u32 = 0xFFFF_FFFF;
pub const VK_SUBPASS_CONTENTS_INLINE: i32 = 0;
pub const VK_PIPELINE_STAGE_HOST_BIT: u32 = 0x0000_4000;
pub const VK_ACCESS_HOST_WRITE_BIT: u32 = 0x0000_8000;
pub const VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: i32 = 45;
// ---------- Вычислительный конвейер ----------
// Константы нужны для расчёта рельефа на видеокарте (`terrain_gpu.rs`).
// Значения — из спецификации Vulkan 1.0, раздел «Fundamentals».
pub const VK_PIPELINE_BIND_POINT_COMPUTE: i32 = 1;
pub const VK_SHADER_STAGE_COMPUTE_BIT: u32 = 0x0000_0020;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: i32 = 7;
pub const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 0x20;
pub const VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT: u32 = 0x0000_0800;
pub const VK_ACCESS_SHADER_WRITE_BIT: u32 = 0x0000_0040;
pub const VK_ACCESS_HOST_READ_BIT: u32 = 0x0000_2000;
pub const VK_WHOLE_SIZE: u64 = u64::MAX;
pub const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: i32 = 29;
pub const VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER: i32 = 44;

/// Привязка буфера в наборе дескрипторов.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorBufferInfo {
    pub buffer: VkBuffer,
    pub offset: u64,
    pub range: u64,
}

/// Создание вычислительного конвейера.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ComputePipelineCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub stage: PipelineShaderStageCreateInfo,
    pub layout: VkPipelineLayout,
    pub base_pipeline_handle: VkPipeline,
    pub base_pipeline_index: i32,
}

/// Барьер памяти между обращением шейдера и чтением с процессора.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferMemoryBarrier {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub src_access_mask: VkFlags,
    pub dst_access_mask: VkFlags,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub buffer: VkBuffer,
    pub offset: u64,
    pub size: u64,
}
pub const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: i32 = 2;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO: i32 = 43;
pub const VK_FENCE_CREATE_SIGNALED_BIT: u32 = 0x1;
pub const VK_QUEUE_FAMILY_IGNORED: u32 = 0xFFFF_FFFF;

pub const VK_BUFFER_USAGE_TRANSFER_SRC_BIT: u32 = 0x1;
pub const VK_BUFFER_USAGE_TRANSFER_DST_BIT: u32 = 0x2;
pub const VK_BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 0x80;

pub const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 0x1;
pub const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 0x2;
pub const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 0x4;

pub const VK_PRESENT_MODE_FIFO_KHR: i32 = 2;
pub const VK_PRESENT_MODE_IMMEDIATE_KHR: i32 = 0;
pub const VK_PRESENT_MODE_MAILBOX_KHR: i32 = 1;
pub const VK_PRESENT_MODE_FIFO_RELAXED_KHR: i32 = 3;

pub const VK_COLOR_SPACE_SRGB_NONLINEAR_KHR: i32 = 0;

// ============ Структуры (порядок полей строго по заголовкам Vulkan) ============

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApplicationInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub p_application_name: *const u8,
    pub application_version: u32,
    pub p_engine_name: *const u8,
    pub engine_version: u32,
    pub api_version: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InstanceCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub p_application_info: *const ApplicationInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Win32SurfaceCreateInfoKhr {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub hinstance: *mut c_void,
    pub hwnd: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Extent2D {
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Offset2D {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect2D {
    pub offset: Offset2D,
    pub extent: Extent2D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SurfaceCapabilitiesKhr {
    pub min_image_count: u32,
    pub max_image_count: u32,
    pub current_extent: Extent2D,
    pub min_image_extent: Extent2D,
    pub max_image_extent: Extent2D,
    pub max_image_array_layers: u32,
    pub supported_transforms: VkFlags,
    pub current_transform: VkFlags,
    pub supported_composite_alpha: VkFlags,
    pub supported_usage_flags: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SurfaceFormatKhr {
    pub format: i32,
    pub color_space: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SurfaceFullScreenExclusiveInfoExt {
    pub s_type: i32,
    pub p_next: StructPtr,
    pub full_screen_exclusive: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SwapchainCreateInfoKhr {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub surface: VkSurfaceKHR,
    pub min_image_count: u32,
    pub image_format: i32,
    pub image_color_space: i32,
    pub image_extent: Extent2D,
    pub image_array_layers: u32,
    pub image_usage: VkFlags,
    pub image_sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub pre_transform: i32,
    pub composite_alpha: VkFlags,
    pub present_mode: i32,
    pub clipped: VkBool32,
    pub old_swapchain: VkSwapchainKHR,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PresentInfoKhr {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const VkSemaphore,
    pub swapchain_count: u32,
    pub p_swapchains: *const VkSwapchainKHR,
    pub p_image_indices: *const u32,
    pub p_results: *mut VkResult,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageSubresourceRange {
    pub aspect_mask: VkFlags,
    pub base_mip_level: u32,
    pub level_count: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageViewCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub image: VkImage,
    pub view_type: i32,
    pub format: i32,
    pub components: [i32; 4],
    pub subresource_range: ImageSubresourceRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AttachmentDescription {
    pub flags: VkFlags,
    pub format: i32,
    pub samples: u32,
    pub load_op: i32,
    pub store_op: i32,
    pub stencil_load_op: i32,
    pub stencil_store_op: i32,
    pub initial_layout: i32,
    pub final_layout: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AttachmentReference {
    pub attachment: u32,
    pub layout: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubpassDescription {
    pub flags: VkFlags,
    pub pipeline_bind_point: i32,
    pub input_attachment_count: u32,
    pub p_input_attachments: *const AttachmentReference,
    pub color_attachment_count: u32,
    pub p_color_attachments: *const AttachmentReference,
    pub p_resolve_attachments: *const AttachmentReference,
    pub p_depth_stencil_attachment: *const AttachmentReference,
    pub preserve_attachment_count: u32,
    pub p_preserve_attachments: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubpassDependency {
    pub src_subpass: u32,
    pub dst_subpass: u32,
    pub src_stage_mask: VkFlags,
    pub dst_stage_mask: VkFlags,
    pub src_access_mask: VkFlags,
    pub dst_access_mask: VkFlags,
    pub dependency_flags: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RenderPassCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub attachment_count: u32,
    pub p_attachments: *const AttachmentDescription,
    pub subpass_count: u32,
    pub p_subpasses: *const SubpassDescription,
    pub dependency_count: u32,
    pub p_dependencies: *const SubpassDependency,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FramebufferCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub render_pass: VkRenderPass,
    pub attachment_count: u32,
    pub p_attachments: *const VkImageView,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShaderModuleCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub code_size: usize,
    pub p_code: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineShaderStageCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub stage: VkFlags,
    pub module: VkShaderModule,
    pub p_name: *const u8,
    pub p_specialization_info: StructPtr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub input_rate: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: i32,
    pub offset: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineVertexInputStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub vertex_binding_description_count: u32,
    pub p_vertex_binding_descriptions: *const VertexInputBindingDescription,
    pub vertex_attribute_description_count: u32,
    pub p_vertex_attribute_descriptions: *const VertexInputAttributeDescription,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineInputAssemblyStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub topology: i32,
    pub primitive_restart_enable: VkBool32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineViewportStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub viewport_count: u32,
    pub p_viewports: *const Viewport,
    pub scissor_count: u32,
    pub p_scissors: *const Rect2D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineRasterizationStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub depth_clamp_enable: VkBool32,
    pub rasterizer_discard_enable: VkBool32,
    pub polygon_mode: i32,
    pub cull_mode: VkFlags,
    pub front_face: i32,
    pub depth_bias_enable: VkBool32,
    pub depth_bias_constant_factor: f32,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_factor: f32,
    pub line_width: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineMultisampleStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub rasterization_samples: u32,
    pub sample_shading_enable: VkBool32,
    pub min_sample_shading: f32,
    pub p_sample_mask: *const u32,
    pub alpha_to_coverage_enable: VkBool32,
    pub alpha_to_one_enable: VkBool32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StencilOpState {
    pub fail_op: i32,
    pub pass_op: i32,
    pub depth_fail_op: i32,
    pub compare_op: i32,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineDepthStencilStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub depth_test_enable: VkBool32,
    pub depth_write_enable: VkBool32,
    pub depth_compare_op: i32,
    pub depth_bounds_test_enable: VkBool32,
    pub stencil_test_enable: VkBool32,
    pub front: StencilOpState,
    pub back: StencilOpState,
    pub min_depth_bounds: f32,
    pub max_depth_bounds: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineColorBlendAttachmentState {
    pub blend_enable: VkBool32,
    pub src_color_blend_factor: i32,
    pub dst_color_blend_factor: i32,
    pub color_blend_op: i32,
    pub src_alpha_blend_factor: i32,
    pub dst_alpha_blend_factor: i32,
    pub alpha_blend_op: i32,
    pub color_write_mask: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineColorBlendStateCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub logic_op_enable: VkBool32,
    pub logic_op: i32,
    pub attachment_count: u32,
    pub p_attachments: *const PipelineColorBlendAttachmentState,
    pub blend_constants: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PushConstantRange {
    pub stage_flags: VkFlags,
    pub offset: u32,
    pub size: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineLayoutCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub set_layout_count: u32,
    pub p_set_layouts: *const VkDescriptorSetLayout,
    pub push_constant_range_count: u32,
    pub p_push_constant_ranges: *const PushConstantRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GraphicsPipelineCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub stage_count: u32,
    pub p_stages: *const PipelineShaderStageCreateInfo,
    pub p_vertex_input_state: *const PipelineVertexInputStateCreateInfo,
    pub p_input_assembly_state: *const PipelineInputAssemblyStateCreateInfo,
    pub p_tessellation_state: StructPtr,
    pub p_viewport_state: *const PipelineViewportStateCreateInfo,
    pub p_rasterization_state: *const PipelineRasterizationStateCreateInfo,
    pub p_multisample_state: *const PipelineMultisampleStateCreateInfo,
    pub p_depth_stencil_state: *const PipelineDepthStencilStateCreateInfo,
    pub p_color_blend_state: *const PipelineColorBlendStateCreateInfo,
    pub p_dynamic_state: StructPtr,
    pub layout: VkPipelineLayout,
    pub render_pass: VkRenderPass,
    pub subpass: u32,
    pub base_pipeline_handle: VkPipeline,
    pub base_pipeline_index: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub size: VkDeviceSize,
    pub usage: VkFlags,
    pub sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryRequirements {
    pub size: VkDeviceSize,
    pub alignment: VkDeviceSize,
    pub memory_type_bits: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PhysicalDeviceFormatProperties {
    pub linear_tiling_features: VkFlags,
    pub optimal_tiling_features: VkFlags,
    pub buffer_features: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryType {
    pub property_flags: VkFlags,
    pub heap_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryHeap {
    pub size: VkDeviceSize,
    pub flags: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PhysicalDeviceMemoryProperties {
    // Порядок строго по спецификации Vulkan: счётчик типов, массив типов,
    // счётчик куч, массив куч.
    pub memory_type_count: u32,
    pub memory_types: [MemoryType; 32],
    pub memory_heap_count: u32,
    pub memory_heaps: [MemoryHeap; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryAllocateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub allocation_size: VkDeviceSize,
    pub memory_type_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub image_type: i32,
    pub format: i32,
    pub extent: Extent3D,
    pub mip_levels: u32,
    pub array_layers: u32,
    pub samples: u32,
    pub tiling: i32,
    pub usage: VkFlags,
    pub sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub initial_layout: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SamplerCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub mag_filter: i32,
    pub min_filter: i32,
    pub mipmap_mode: i32,
    pub address_mode_u: i32,
    pub address_mode_v: i32,
    pub address_mode_w: i32,
    pub mip_lod_bias: f32,
    pub anisotropy_enable: VkBool32,
    pub max_anisotropy: f32,
    pub compare_enable: VkBool32,
    pub compare_op: i32,
    pub min_lod: f32,
    pub max_lod: f32,
    pub border_color: i32,
    pub unnormalized_coordinates: VkBool32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptor_type: i32,
    pub descriptor_count: u32,
    pub stage_flags: VkFlags,
    pub p_immutable_samplers: *const VkSampler,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorSetLayoutCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub binding_count: u32,
    pub p_bindings: *const DescriptorSetLayoutBinding,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorPoolSize {
    pub ty: i32,
    pub descriptor_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorPoolCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub max_sets: u32,
    pub pool_size_count: u32,
    pub p_pool_sizes: *const DescriptorPoolSize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorSetAllocateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub descriptor_pool: VkDescriptorPool,
    pub descriptor_set_count: u32,
    pub p_set_layouts: *const VkDescriptorSetLayout,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DescriptorImageInfo {
    pub sampler: VkSampler,
    pub image_view: VkImageView,
    pub image_layout: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WriteDescriptorSet {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub dst_set: VkDescriptorSet,
    pub dst_binding: u32,
    pub dst_array_element: u32,
    pub descriptor_count: u32,
    pub descriptor_type: i32,
    pub p_image_info: *const DescriptorImageInfo,
    pub p_buffer_info: StructPtr,
    pub p_texel_buffer_view: StructPtr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandPoolCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub queue_family_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandBufferAllocateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub command_pool: VkCommandPool,
    pub level: i32,
    pub command_buffer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandBufferBeginInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub p_inheritance_info: StructPtr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClearValue {
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClearValueDepth {
    pub depth: f32,
    pub stencil: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RenderPassBeginInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub render_pass: VkRenderPass,
    pub framebuffer: VkFramebuffer,
    pub render_area: Rect2D,
    pub clear_value_count: u32,
    pub p_clear_values: *const c_void,
}

/// Разметка линейного изображения (vkGetImageSubresourceLayout).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubresourceLayout {
    pub offset: u64,
    pub size: u64,
    pub row_pitch: u64,
    pub array_pitch: u64,
    pub depth_pitch: u64,
}

/// Значение очистки цвета (vkCmdClearColorImage).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClearColorValue {
    pub float32: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageMemoryBarrier {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub src_access_mask: VkFlags,
    pub dst_access_mask: VkFlags,
    pub old_layout: i32,
    pub new_layout: i32,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub image: VkImage,
    pub subresource_range: ImageSubresourceRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferImageCopy {
    pub buffer_offset: VkDeviceSize,
    pub buffer_row_length: u32,
    pub buffer_image_height: u32,
    pub image_subresource: ImageSubresourceLayers,
    pub image_offset: Offset3D,
    pub image_extent: Extent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageSubresourceLayers {
    pub aspect_mask: VkFlags,
    pub mip_level: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// Подресурс изображения без числа слоёв (vkGetImageSubresourceLayout).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageSubresource {
    pub aspect_mask: VkFlags,
    pub mip_level: u32,
    pub array_layer: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Offset3D {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Extent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubmitInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const VkSemaphore,
    pub p_wait_dst_stage_mask: *const VkFlags,
    pub command_buffer_count: u32,
    pub p_command_buffers: *const VkCommandBuffer,
    pub signal_semaphore_count: u32,
    pub p_signal_semaphores: *const VkSemaphore,
}

/// Есть ли нужное расширение в списке, который вернул драйвер.
pub fn has_extension(list: &[*const u8], name: &str) -> bool {
    list.iter().any(|p| unsafe { c_str(*p) == name })
}

/// Прочитать строку с завершающим нулём из драйвера.
pub unsafe fn c_str(p: *const u8) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *p.add(len) != 0 && len < 4096 {
        len += 1;
    }
    let bytes = std::slice::from_raw_parts(p, len);
    String::from_utf8_lossy(bytes).into_owned()
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FenceCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SemaphoreCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DeviceQueueCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub queue_family_index: u32,
    pub queue_count: u32,
    pub p_queue_priorities: *const f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DeviceCreateInfo {
    pub s_type: VkStructureType,
    pub p_next: StructPtr,
    pub flags: VkFlags,
    pub queue_create_info_count: u32,
    pub p_queue_create_infos: *const DeviceQueueCreateInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
    pub p_enabled_features: StructPtr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueueFamilyProperties {
    pub queue_flags: VkFlags,
    pub queue_count: u32,
    pub timestamp_valid_bits: u32,
    pub min_image_transfer_granularity: Extent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PhysicalDeviceProperties {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: i32,
    pub device_name: [u8; 256],
    pub pipeline_cache_uuid: [u8; 16],
    pub limits: [u32; 256],
    pub sparse_properties: [u32; 8],
}

pub fn api_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// Строка с завершающим нулём для передачи в Vulkan.
pub fn cstr(s: &'static str) -> *const u8 {
    // Строки берём из статики, чтобы не держать Vec живым.
    let bytes = s.as_bytes();
    let mut v = Vec::with_capacity(bytes.len() + 1);
    v.extend_from_slice(bytes);
    v.push(0);
    // Утечка минимальна (несколько десятков байт на старте) и безопасна:
    // указатель живёт столько же, сколько процесс.
    let leaked: &'static [u8] = Box::leak(v.into_boxed_slice());
    leaked.as_ptr()
}
