//! Расчёт рельефа на видеокарте.
//!
//! Процессор строит чанк циклом: 32 x 32 колонки, на каждую — высота через
//! четыре октавы шума, потом пещеры ещё двумя шумами на каждый блок. Это
//! сотни тысяч операций над float на один чанк, и всё это делает один поток
//! процессора, пока видеоядро простаивает.
//!
//! Здесь та же самая математика повторена в вычислительном шейдере:
//! процессор шлёт в видеокарту список координат колонок, получает обратно
//! готовые высоты и признак пещеры для каждого блока. Формулы обязаны
//! совпадать бит в бит с `world.rs` — иначе чанк из видеокарты перестанет
//! стыковаться с чанком, собранным на процессоре, и на стыке появится шов.
//! Совпадение проверяет тест `рельеф_с_видеокарты_совпадает_с_процессором`.
//!
//! Без видеокарты (или при ошибке драйвера) игра просто считает на
//! процессоре: конвейер — ускорение, а не условие запуска.

use std::ffi::c_void;
use std::ptr;

use rustcraft_core::world::{cave_at, height_at_seed};

use crate::vk::{self, *};

// ---------------------------------------------------------------------------
// Разметка памяти
// ---------------------------------------------------------------------------

/// Сколько колонок считается за один запуск конвейера.
///
/// 1024 колонки — это ровно один чанк (32 x 32). Размер держим
/// фиксированным, чтобы буферы создавались один раз, а не на каждый чанк.
pub const COLS: usize = 32 * 32;

/// Высота мира, в блоках. Должна совпадать с `rustcraft_core::world::CY`.
pub const CY: usize = 256;

/// Вход шейдера: координаты колонки.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ColumnIn {
    x: i32,
    z: i32,
    _pad0: i32,
    _pad1: i32,
}

/// Выход шейдера: высота колонки и маска пустот по блокам.
///
/// Маска — 256 бит на колонку (по биту на блок). Храним как восемь u32:
/// упаковывать в один буфер дешевле, чем гонять 256 байт на колонку.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ColumnOut {
    height: i32,
    mask: [u32; 8],
}

/// Параметры запуска: сид мира.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    seed: u32,
    count: u32,
}

// ---------------------------------------------------------------------------
// Конвейер
// ---------------------------------------------------------------------------

/// Готовый конвейер вместе с буферами и набором дескрипторов.
pub struct TerrainGpu {
    /// Физический адаптер: нужен для запроса типов памяти.
    physical: VkPhysicalDevice,
    pipeline: VkPipeline,
    layout: VkPipelineLayout,
    descriptor_layout: VkDescriptorSetLayout,
    descriptor_pool: VkDescriptorPool,
    descriptor_set: VkDescriptorSet,
    command_pool: VkCommandPool,
    command_buffer: VkCommandBuffer,
    fence: VkFence,
    queue: VkQueue,
    in_buf: VkBuffer,
    in_mem: VkDeviceMemory,
    out_buf: VkBuffer,
    out_mem: VkDeviceMemory,
    par_buf: VkBuffer,
    par_mem: VkDeviceMemory,
    /// Буфер готовых блоков: 256 номеров на колонку. Нужен только варианту
    /// `build_blocks`; обычному расчёту высот он не мешает.
    blk_buf: VkBuffer,
    blk_mem: VkDeviceMemory,
    /// Сколько колонок посчитано за последний запуск — для отчёта.
    last_count: u32,
}

impl TerrainGpu {
    /// Собрать конвейер. `None` — видеокарта не справилась, считаем на
    /// процессоре.
    ///
    /// # Safety
    /// Вызывающий обязан гарантировать, что `device`, `queue` и
    /// `command_pool` живы дольше возвращённого объекта.
    pub unsafe fn new(
        device: VkDevice,
        physical: VkPhysicalDevice,
        queue: VkQueue,
        command_pool: VkCommandPool,
        spirv: &[u8],
    ) -> Option<Self> {
        let v = vk::lib()?;

        // ---------- Модуль шейдера ----------
        let module = create_module(device, spirv)?;

        // ---------- Раскладка дескрипторов ----------
        // Три storage-буфера: вход, выход, параметры.
        let mut bindings: Vec<DescriptorSetLayoutBinding> = Vec::new();
        for (i, _) in (0..4).enumerate() {
            bindings.push(DescriptorSetLayoutBinding {
                binding: i as u32,
                descriptor_type: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
                descriptor_count: 1,
                stage_flags: VK_SHADER_STAGE_COMPUTE_BIT,
                p_immutable_samplers: ptr::null(),
            });
        }
        let mut dsl_info: DescriptorSetLayoutCreateInfo = std::mem::zeroed();
        dsl_info.s_type = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO;
        dsl_info.binding_count = bindings.len() as u32;
        dsl_info.p_bindings = bindings.as_ptr();
        let mut descriptor_layout = VkDescriptorSetLayout::NULL;
        if (v.vkCreateDescriptorSetLayout)(
            device,
            &dsl_info as *const _ as *const c_void,
            ptr::null(),
            &mut descriptor_layout,
        ) != VK_SUCCESS
        {
            (v.vkDestroyShaderModule)(device, module, ptr::null());
            return None;
        }

        // ---------- Раскладка конвейера ----------
        let mut pl_info: PipelineLayoutCreateInfo = std::mem::zeroed();
        pl_info.s_type = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
        pl_info.set_layout_count = 1;
        pl_info.p_set_layouts = &descriptor_layout;
        let mut layout = VkPipelineLayout::NULL;
        if (v.vkCreatePipelineLayout)(
            device,
            &pl_info as *const _ as *const c_void,
            ptr::null(),
            &mut layout,
        ) != VK_SUCCESS
        {
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            (v.vkDestroyShaderModule)(device, module, ptr::null());
            return None;
        }

        // ---------- Конвейер ----------
        let mut stage: PipelineShaderStageCreateInfo = std::mem::zeroed();
        stage.s_type = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
        stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
        stage.module = module;
        stage.p_name = b"main\0".as_ptr();

        let mut cp_info: ComputePipelineCreateInfo = std::mem::zeroed();
        cp_info.s_type = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO;
        cp_info.stage = stage;
        cp_info.layout = layout;

        let mut pipeline = VkPipeline::NULL;
        let r = (v.vkCreateComputePipelines)(
            device,
            VkPipelineCache::NULL,
            1,
            &cp_info as *const _ as *const c_void,
            ptr::null(),
            &mut pipeline,
        );
        // Модуль больше не нужен — конвейер его забрал.
        (v.vkDestroyShaderModule)(device, module, ptr::null());
        if r != VK_SUCCESS {
            println!("vkCreateComputePipelines: код {r}");
            (v.vkDestroyPipelineLayout)(device, layout, ptr::null());
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            return None;
        }

        // ---------- Буферы ----------
        let in_size = (COLS * std::mem::size_of::<ColumnIn>()) as u64;
        let out_size = (COLS * std::mem::size_of::<ColumnOut>()) as u64;
        let par_size = std::mem::size_of::<Params>() as u64;
        let usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;

        let (in_buf, in_mem) = create_buffer(device, physical, in_size, usage)?;
        let (out_buf, out_mem) = match create_buffer(device, physical, out_size, usage) {
            Some(x) => x,
            None => {
                destroy_buffer(device, in_buf, in_mem);
                return None;
            }
        };
        let (par_buf, par_mem) = match create_buffer(device, physical, par_size, usage) {
            Some(x) => x,
            None => {
                destroy_buffer(device, in_buf, in_mem);
                destroy_buffer(device, out_buf, out_mem);
                return None;
            }
        };
        // Буфер готовых блоков: 1024 колонки по 256 номеров по 4 байта.
        let blk_size = (COLS * CY * std::mem::size_of::<u32>()) as u64;
        let (blk_buf, blk_mem) = match create_buffer(device, physical, blk_size, usage) {
            Some(x) => x,
            None => {
                destroy_buffer(device, in_buf, in_mem);
                destroy_buffer(device, out_buf, out_mem);
                destroy_buffer(device, par_buf, par_mem);
                return None;
            }
        };

        // ---------- Пул и набор дескрипторов ----------
        let mut pool_size: DescriptorPoolSize = std::mem::zeroed();
        pool_size.ty = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
        pool_size.descriptor_count = 4;
        let mut dp_info: DescriptorPoolCreateInfo = std::mem::zeroed();
        dp_info.s_type = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO;
        dp_info.max_sets = 1;
        dp_info.pool_size_count = 1;
        dp_info.p_pool_sizes = &pool_size;
        let mut descriptor_pool = VkDescriptorPool::NULL;
        if (v.vkCreateDescriptorPool)(
            device,
            &dp_info as *const _ as *const c_void,
            ptr::null(),
            &mut descriptor_pool,
        ) != VK_SUCCESS
        {
            destroy_buffer(device, in_buf, in_mem);
            destroy_buffer(device, out_buf, out_mem);
            destroy_buffer(device, par_buf, par_mem);
            (v.vkDestroyPipeline)(device, pipeline, ptr::null());
            (v.vkDestroyPipelineLayout)(device, layout, ptr::null());
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            return None;
        }

        let mut ds_alloc: DescriptorSetAllocateInfo = std::mem::zeroed();
        ds_alloc.s_type = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO;
        ds_alloc.descriptor_pool = descriptor_pool;
        ds_alloc.descriptor_set_count = 1;
        ds_alloc.p_set_layouts = &descriptor_layout;
        let mut descriptor_set = VkDescriptorSet::NULL;
        if (v.vkAllocateDescriptorSets)(
            device,
            &ds_alloc as *const _ as *const c_void,
            &mut descriptor_set,
        ) != VK_SUCCESS
        {
            (v.vkDestroyDescriptorPool)(device, descriptor_pool, ptr::null());
            destroy_buffer(device, in_buf, in_mem);
            destroy_buffer(device, out_buf, out_mem);
            destroy_buffer(device, par_buf, par_mem);
            (v.vkDestroyPipeline)(device, pipeline, ptr::null());
            (v.vkDestroyPipelineLayout)(device, layout, ptr::null());
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            return None;
        }

        // ---------- Привязка буферов ----------
        let infos = [
            buffer_info(in_buf, in_size),
            buffer_info(out_buf, out_size),
            buffer_info(par_buf, par_size),
            buffer_info(blk_buf, blk_size),
        ];
        let mut writes: Vec<WriteDescriptorSet> = Vec::new();
        for (i, bi) in infos.iter().enumerate() {
            let mut w: WriteDescriptorSet = std::mem::zeroed();
            w.s_type = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
            w.dst_set = descriptor_set;
            w.dst_binding = i as u32;
            w.descriptor_count = 1;
            w.descriptor_type = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
            w.p_buffer_info = bi as *const DescriptorBufferInfo as *const c_void;
            writes.push(w);
        }
        (v.vkUpdateDescriptorSets)(
            device,
            writes.len() as u32,
            writes.as_ptr() as *const c_void,
            0,
            ptr::null(),
        );

        // ---------- Командный буфер и забор ----------
        let mut cb_alloc: CommandBufferAllocateInfo = std::mem::zeroed();
        cb_alloc.s_type = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO;
        cb_alloc.command_pool = command_pool;
        cb_alloc.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY;
        cb_alloc.command_buffer_count = 1;
        let mut command_buffer = VkCommandBuffer::NULL;
        if (v.vkAllocateCommandBuffers)(
            device,
            &cb_alloc as *const _ as *const c_void,
            &mut command_buffer,
        ) != VK_SUCCESS
        {
            (v.vkDestroyDescriptorPool)(device, descriptor_pool, ptr::null());
            destroy_buffer(device, in_buf, in_mem);
            destroy_buffer(device, out_buf, out_mem);
            destroy_buffer(device, par_buf, par_mem);
            (v.vkDestroyPipeline)(device, pipeline, ptr::null());
            (v.vkDestroyPipelineLayout)(device, layout, ptr::null());
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            return None;
        }

        let mut fence_info: FenceCreateInfo = std::mem::zeroed();
        fence_info.s_type = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO;
        // Забор сразу в «сигнальном» состоянии: первый запуск не должен
        // ждать события, которого не было.
        fence_info.flags = VK_FENCE_CREATE_SIGNALED_BIT;
        let mut fence = VkFence::NULL;
        if (v.vkCreateFence)(
            device,
            &fence_info as *const _ as *const c_void,
            ptr::null(),
            &mut fence,
        ) != VK_SUCCESS
        {
            (v.vkDestroyDescriptorPool)(device, descriptor_pool, ptr::null());
            destroy_buffer(device, in_buf, in_mem);
            destroy_buffer(device, out_buf, out_mem);
            destroy_buffer(device, par_buf, par_mem);
            (v.vkDestroyPipeline)(device, pipeline, ptr::null());
            (v.vkDestroyPipelineLayout)(device, layout, ptr::null());
            (v.vkDestroyDescriptorSetLayout)(device, descriptor_layout, ptr::null());
            return None;
        }

        Some(TerrainGpu {
            physical,
            pipeline,
            layout,
            descriptor_layout,
            descriptor_pool,
            descriptor_set,
            command_pool,
            command_buffer,
            fence,
            queue,
            in_buf,
            in_mem,
            out_buf,
            out_mem,
            par_buf,
            par_mem,
            blk_buf,
            blk_mem,
            last_count: 0,
        })
    }

    /// Посчитать рельеф для `COLS` колонок одного чанка.
    ///
    /// Возвращает (высоты, маски пустот) — по паре на колонку, в том же
    /// порядке, в каком колонки переданы во входном буфере.
    ///
    /// # Safety
    /// Должен вызываться только на живом устройстве, вне начала кадра,
    /// когда командный буфер не занят другой работой.
    pub unsafe fn run(
        &mut self,
        device: VkDevice,
        seed: u32,
        columns: &[(i32, i32)],
    ) -> Option<(Vec<i32>, Vec<[u32; 8]>)> {
        let v = vk::lib()?;
        let n = columns.len().min(COLS);
        if n == 0 {
            return None;
        }

        // ---------- Заполнить вход ----------
        self.fill_input(device, seed, columns, n)?;

        // ---------- Записать команды ----------
        let mut begin: CommandBufferBeginInfo = std::mem::zeroed();
        begin.s_type = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
        begin.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
        if (v.vkBeginCommandBuffer)(self.command_buffer, &begin as *const _ as *const c_void)
            != VK_SUCCESS
        {
            return None;
        }

        (v.vkCmdBindPipeline)(
            self.command_buffer,
            VK_PIPELINE_BIND_POINT_COMPUTE,
            self.pipeline,
        );
        (v.vkCmdBindDescriptorSets)(
            self.command_buffer,
            VK_PIPELINE_BIND_POINT_COMPUTE,
            self.layout,
            0,
            1,
            &self.descriptor_set,
            0,
            ptr::null(),
        );
        // Одна рабочая группа — 64 колонки, значит групп `n / 64` с округлением.
        let groups = ((n as u32) + 63) / 64;
        (v.vkCmdDispatch)(self.command_buffer, groups, 1, 1);

        // Барьер: результат шейдера должен быть виден процессору, а не только
        // видеокарте. Без него `vkMapMemory` вернёт старые нули.
        let mut barrier: BufferMemoryBarrier = std::mem::zeroed();
        barrier.s_type = VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER;
        barrier.src_access_mask = VK_ACCESS_SHADER_WRITE_BIT;
        barrier.dst_access_mask = VK_ACCESS_HOST_READ_BIT;
        barrier.buffer = self.out_buf;
        barrier.offset = 0;
        barrier.size = VK_WHOLE_SIZE;
        (v.vkCmdPipelineBarrier)(
            self.command_buffer,
            VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
            VK_PIPELINE_STAGE_HOST_BIT,
            0,
            0,
            ptr::null(),
            1,
            &barrier as *const _ as *const c_void,
            0,
            ptr::null(),
        );

        if (v.vkEndCommandBuffer)(self.command_buffer) != VK_SUCCESS {
            return None;
        }

        // ---------- Отправить ----------
        let cmds = [self.command_buffer];
        let mut submit: SubmitInfo = std::mem::zeroed();
        submit.s_type = VK_STRUCTURE_TYPE_SUBMIT_INFO;
        submit.command_buffer_count = 1;
        submit.p_command_buffers = cmds.as_ptr();
        (v.vkResetFences)(device, 1, &self.fence);
        let r = (v.vkQueueSubmit)(
            self.queue,
            1,
            &submit as *const _ as *const c_void,
            self.fence,
        );
        if r != VK_SUCCESS {
            return None;
        }
        let r = (v.vkWaitForFences)(device, 1, &self.fence, VK_TRUE, 1_000_000_000);
        if r != VK_SUCCESS {
            return None;
        }

        // ---------- Прочитать результат ----------
        let out_size = (COLS * std::mem::size_of::<ColumnOut>()) as u64;
        let ptr_out = map(device, self.out_mem, out_size)?;
        let mut heights = Vec::with_capacity(n);
        let mut masks = Vec::with_capacity(n);
        {
            let src = ptr_out as *const ColumnOut;
            for i in 0..n {
                let o = *src.add(i);
                heights.push(o.height);
                masks.push(o.mask);
            }
        }
        unmap(device, self.out_mem);

        self.last_count = n as u32;
        let _ = self.command_pool;
        Some((heights, masks))
    }

    /// Посчитать готовые блоки для `COLS` колонок.
    ///
    /// Возвращает по 256 номеров блоков на колонку: `out[i * 256 + y]` —
    /// блок в уровне `y` колонки `i`. Порядок колонок тот же, что на входе.
    ///
    /// # Safety
    /// Как у `run`: живое устройство, командный буфер свободен.
    pub unsafe fn run_blocks(
        &mut self,
        device: VkDevice,
        seed: u32,
        columns: &[(i32, i32)],
    ) -> Option<Vec<u32>> {
        let v = vk::lib()?;
        let n = columns.len().min(COLS);
        if n == 0 {
            return None;
        }

        // Вход и параметры — те же, что у `run`. Разносим по общему
        // помощнику, чтобы не расходились.
        self.fill_input(device, seed, columns, n)?;

        // ---------- Записать команды ----------
        let mut begin: CommandBufferBeginInfo = std::mem::zeroed();
        begin.s_type = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
        begin.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
        if (v.vkBeginCommandBuffer)(self.command_buffer, &begin as *const _ as *const c_void)
            != VK_SUCCESS
        {
            return None;
        }
        (v.vkCmdBindPipeline)(
            self.command_buffer,
            VK_PIPELINE_BIND_POINT_COMPUTE,
            self.pipeline,
        );
        (v.vkCmdBindDescriptorSets)(
            self.command_buffer,
            VK_PIPELINE_BIND_POINT_COMPUTE,
            self.layout,
            0,
            1,
            &self.descriptor_set,
            0,
            ptr::null(),
        );
        let groups = ((n as u32) + 63) / 64;
        (v.vkCmdDispatch)(self.command_buffer, groups, 1, 1);

        // Барьер: результат шейдера должен стать виден процессору.
        let mut barrier: BufferMemoryBarrier = std::mem::zeroed();
        barrier.s_type = VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER;
        barrier.src_access_mask = VK_ACCESS_SHADER_WRITE_BIT;
        barrier.dst_access_mask = VK_ACCESS_HOST_READ_BIT;
        barrier.buffer = self.blk_buf;
        barrier.offset = 0;
        barrier.size = VK_WHOLE_SIZE;
        (v.vkCmdPipelineBarrier)(
            self.command_buffer,
            VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
            VK_PIPELINE_STAGE_HOST_BIT,
            0,
            0,
            ptr::null(),
            1,
            &barrier as *const _ as *const c_void,
            0,
            ptr::null(),
        );

        if (v.vkEndCommandBuffer)(self.command_buffer) != VK_SUCCESS {
            return None;
        }

        let cmds = [self.command_buffer];
        let mut submit: SubmitInfo = std::mem::zeroed();
        submit.s_type = VK_STRUCTURE_TYPE_SUBMIT_INFO;
        submit.command_buffer_count = 1;
        submit.p_command_buffers = cmds.as_ptr();
        (v.vkResetFences)(device, 1, &self.fence);
        let r = (v.vkQueueSubmit)(
            self.queue,
            1,
            &submit as *const _ as *const c_void,
            self.fence,
        );
        if r != VK_SUCCESS {
            return None;
        }
        if (v.vkWaitForFences)(device, 1, &self.fence, VK_TRUE, 1_000_000_000) != VK_SUCCESS {
            return None;
        }

        // ---------- Прочитать результат ----------
        let blk_size = (COLS * CY * std::mem::size_of::<u32>()) as u64;
        let ptr_blk = map(device, self.blk_mem, blk_size)?;
        let mut out = vec![0u32; n * CY];
        {
            let src = ptr_blk as *const u32;
            for i in 0..n {
                for y in 0..CY {
                    out[i * CY + y] = *src.add(i * CY + y);
                }
            }
        }
        unmap(device, self.blk_mem);

        self.last_count = n as u32;
        Some(out)
    }

    /// Заполнить входной буфер координатами колонок и параметрами.
    unsafe fn fill_input(
        &mut self,
        device: VkDevice,
        seed: u32,
        columns: &[(i32, i32)],
        n: usize,
    ) -> Option<()> {
        let ptr_in = map(device, self.in_mem, (COLS * std::mem::size_of::<ColumnIn>()) as u64)?;
        {
            let dst = ptr_in as *mut ColumnIn;
            for i in 0..COLS {
                let (x, z) = if i < n { columns[i] } else { (0, 0) };
                *dst.add(i) = ColumnIn {
                    x,
                    z,
                    _pad0: 0,
                    _pad1: 0,
                };
            }
        }
        unmap(device, self.in_mem);

        let par_size = std::mem::size_of::<Params>() as u64;
        let ptr_par = map(device, self.par_mem, par_size)?;
        {
            let dst = ptr_par as *mut Params;
            *dst = Params {
                seed,
                count: n as u32,
            };
        }
        unmap(device, self.par_mem);
        Some(())
    }

    /// Посчитать рельеф одного чанка и разложить блоки по массиву.
    ///
    /// Возвращает чанк с рельефом, но без деревьев и без карты высот:
    /// деревья ставятся на процессоре (`plant_trees`), карта считается там
    /// же (`compute_top`). Разделение не случайное — дерево читает блок на
    /// поверхности, а шейдер такого порядка обхода не выражает.
    ///
    /// `None` — видеокарта не справилась, надо считать обычным путём.
    ///
    /// # Safety
    /// Живое устройство; командный буфер свободен.
    pub unsafe fn chunk_blocks(
        &mut self,
        device: VkDevice,
        seed: u32,
        cx: i32,
        cz: i32,
    ) -> Option<rustcraft_core::world::Chunk> {
        use rustcraft_core::world::{Chunk, CX, CZ};
        // Колонки обходим в том же порядке, что и процессор: по `z`, внутри
        // по `x`. Тогда индекс колонки `i` отвечает паре `(x, z)` напрямую,
        // без пересчёта.
        let mut columns = Vec::with_capacity(CX * CZ);
        for z in 0..CZ {
            for x in 0..CX {
                columns.push((
                    cx * CX as i32 + x as i32,
                    cz * CZ as i32 + z as i32,
                ));
            }
        }
        let blocks = self.run_blocks(device, seed, &columns)?;
        let mut chunk = Chunk::new();
        for z in 0..CZ {
            for x in 0..CX {
                let i = z * CX + x;
                for y in 0..CY {
                    chunk.blocks[(y << 10) | (z << 5) | x] = blocks[i * CY + y] as u8;
                }
            }
        }
        Some(chunk)
    }

    /// Сколько колонок посчитано за последний запуск.
    pub fn last_count(&self) -> u32 {
        self.last_count
    }

    /// Освободить всё созданное. Вызывать перед `vkDestroyDevice`.
    ///
    /// # Safety
    /// Только на живом устройстве и когда конвейер уже не используется.
    pub unsafe fn destroy(&mut self, device: VkDevice) {
        let Some(v) = vk::lib() else { return };
        (v.vkDestroyFence)(device, self.fence, ptr::null());
        (v.vkDestroyDescriptorPool)(device, self.descriptor_pool, ptr::null());
        destroy_buffer(device, self.in_buf, self.in_mem);
        destroy_buffer(device, self.out_buf, self.out_mem);
        destroy_buffer(device, self.par_buf, self.par_mem);
        destroy_buffer(device, self.blk_buf, self.blk_mem);
        (v.vkDestroyPipeline)(device, self.pipeline, ptr::null());
        (v.vkDestroyPipelineLayout)(device, self.layout, ptr::null());
        (v.vkDestroyDescriptorSetLayout)(device, self.descriptor_layout, ptr::null());
        (v.vkFreeCommandBuffers)(
            device,
            self.command_pool,
            1,
            &self.command_buffer,
        );
    }
}

// ---------------------------------------------------------------------------
// Сверка с процессором
// ---------------------------------------------------------------------------

/// Очередь с поддержкой вычислений.
const VK_QUEUE_COMPUTE_BIT: u32 = 0x0000_0002;

/// Самопроверка: собрать конвейер, посчитать рельеф и сверить с эталоном.
///
/// Запуск: `set RUSTCRAFT_GPU_TERRAIN=1 && rustcraft.exe`.
/// Печатает в консоль, сколько колонок совпало.
pub fn self_test() {
    let v = match vk::lib() {
        Some(v) => v,
        None => {
            println!("Vulkan не загрузился — проверить нечего.");
            return;
        }
    };

    // Экземпляр без поверхности: нам нужен только вычислительный конвейер.
    let mut app_info: ApplicationInfo = unsafe { std::mem::zeroed() };
    app_info.s_type = VK_STRUCTURE_TYPE_APPLICATION_INFO;
    app_info.p_application_name = b"rustcraft-self-test\0".as_ptr();
    app_info.application_version = 1;
    app_info.p_engine_name = b"rustcraft\0".as_ptr();
    app_info.engine_version = 1;
    app_info.api_version = (1 << 22) | (1 << 12); // Vulkan 1.1

    let mut ici: InstanceCreateInfo = unsafe { std::mem::zeroed() };
    ici.s_type = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
    ici.p_application_info = &app_info;
    let mut instance = VkInstance::NULL;
    let r = unsafe {
        (v.vkCreateInstance)(&ici as *const _ as *const c_void, ptr::null(), &mut instance)
    };
    if r != VK_SUCCESS {
        println!("vkCreateInstance: код {r}");
        return;
    }

    let mut count = 0u32;
    unsafe { (v.vkEnumeratePhysicalDevices)(instance, &mut count, ptr::null_mut()) };
    if count == 0 {
        println!("Видеокарт с Vulkan нет.");
        unsafe { (v.vkDestroyInstance)(instance, ptr::null()) };
        return;
    }
    let mut devices = vec![VkPhysicalDevice::NULL; count as usize];
    unsafe {
        (v.vkEnumeratePhysicalDevices)(instance, &mut count, devices.as_mut_ptr());
    }
    let physical = devices[0];

    // Семейство очередей с вычислительной поддержкой.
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
    let fam = fams
        .iter()
        .position(|q| q.queue_flags & VK_QUEUE_COMPUTE_BIT != 0)
        .unwrap_or(0) as u32;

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
    let mut command_pool = VkCommandPool::NULL;
    unsafe {
        (v.vkCreateCommandPool)(
            device,
            &cpi as *const _ as *const c_void,
            ptr::null(),
            &mut command_pool,
        )
    };

    let shader = crate::terrain_shader::build();
    println!("шейдер собран: {} байт", shader.bytes.len());
    // Печатаем до обращения к драйверу: если процесс упадёт внутри
    // vkCreateShaderModule, будет видно, что упал именно он.
    std::io::Write::flush(&mut std::io::stdout()).ok();
    // Складываем рядом с исполняемым файлом — удобно прогнать spirv-val.
    let _ = std::fs::write("terrain.spv", &shader.bytes);

    // Отдельно собираем шейдер блоков: он крупнее в разы, и если сборка
    // падает, лучше узнать об этом здесь, а не в момент запуска игры.
    let blocks_shader = crate::terrain_shader::build_blocks();
    println!("шейдер блоков собран: {} байт", blocks_shader.bytes.len());
    std::io::Write::flush(&mut std::io::stdout()).ok();
    let _ = std::fs::write("terrain_blocks.spv", &blocks_shader.bytes);

    let Some(mut gpu) = (unsafe {
        TerrainGpu::new(device, physical, queue, command_pool, &shader.bytes)
    }) else {
        println!("конвейер не создался — видеокарта отказалась от шейдера");
        unsafe {
            (v.vkDestroyCommandPool)(device, command_pool, ptr::null());
            (v.vkDestroyDevice)(device, ptr::null());
            (v.vkDestroyInstance)(instance, ptr::null());
        }
        return;
    };

    // Проверяем на куске мира: 32×32 колонки — ровно один вызов.
    //
    // Колонки идут вплотную и построчно по одному целому чанку. Шаг 7,
    // который стоял здесь раньше, годился для сверки высот, но для сверки
    // блоков с миром нужен шаг 1: иначе «колонка i» не отвечает блоку
    // чанка, и сравнение показывало расхождения на ровном месте.
    let mut columns = Vec::with_capacity(COLS);
    for z in 0..32 {
        for x in 0..32 {
            columns.push((x as i32 - 64, z as i32 - 64));
        }
    }
    let seed = 20240601u32;

    let start = std::time::Instant::now();
    let gpu_res = unsafe { gpu.run(device, seed, &columns) };
    let gpu_time = start.elapsed();

    let start = std::time::Instant::now();
    let (cpu_h, cpu_m) = compute_cpu(seed, &columns);
    let cpu_time = start.elapsed();

    match gpu_res {
        Some((gh, gm)) => {
            let mut h_ok = 0;
            let mut m_ok = 0;
            let mut first_bad = None;
            for i in 0..columns.len() {
                if gh[i] == cpu_h[i] {
                    h_ok += 1;
                } else if first_bad.is_none() {
                    first_bad = Some((i, gh[i], cpu_h[i]));
                }
                if gm[i] == cpu_m[i] {
                    m_ok += 1;
                }
            }
            println!(
                "колонок: {}, высота совпала: {h_ok}, маска совпала: {m_ok}",
                columns.len()
            );
            if let Some((i, g, c)) = first_bad {
                println!(
                    "первое расхождение: колонка {i} ({}, {}), GPU {g}, CPU {c}",
                    columns[i].0, columns[i].1
                );
            }
            println!("время: видеокарта {gpu_time:?}, процессор {cpu_time:?}");
        }
        None => println!("запуск конвейера не удался"),
    }

    // ---------- Проверка готовых блоков ----------
    // Второй конвейер нужен потому, что набор дескрипторов у него другой
    // шейдер — но буферы те же, поэтому старый конвейер сначала убираем.
    unsafe {
        gpu.destroy(device);
    }
    let Some(mut gpu_blocks) = (unsafe {
        TerrainGpu::new(device, physical, queue, command_pool, &blocks_shader.bytes)
    }) else {
        println!("конвейер блоков не создался");
        unsafe {
            (v.vkDestroyCommandPool)(device, command_pool, ptr::null());
            (v.vkDestroyDevice)(device, ptr::null());
            (v.vkDestroyInstance)(instance, ptr::null());
        }
        return;
    };

    let start = std::time::Instant::now();
    let gpu_blk = unsafe { gpu_blocks.run_blocks(device, seed, &columns) };
    let gpu_blk_time = start.elapsed();

    let start = std::time::Instant::now();
    let cpu_blk = compute_cpu_blocks(seed, &columns);
    let cpu_blk_time = start.elapsed();

    match gpu_blk {
        Some(gb) => {
            let mut ok = 0usize;
            let mut first_bad = None;
            for i in 0..columns.len() {
                for y in 0..CY {
                    let g = gb[i * CY + y];
                    let c = cpu_blk[i * CY + y] as u32;
                    if g == c {
                        ok += 1;
                    } else if first_bad.is_none() {
                        first_bad = Some((columns[i], y, g, c));
                    }
                }
            }
            let total = columns.len() * CY;
            println!("блоков: {total}, совпало: {ok}");
            if let Some((col, y, g, c)) = first_bad {
                println!(
                    "первое расхождение блока: колонка ({}, {}), y = {y}, GPU {g}, CPU {c}",
                    col.0, col.1
                );
            }
            println!("время блоков: видеокарта {gpu_blk_time:?}, процессор {cpu_blk_time:?}");
            // Главная проверка: не со своей копией формулы, а с настоящим
            // генератором чанка. Копия может повторять ту же ошибку, что и
            // шейдер, — тогда сверка «всё совпало» ничего не докажет.
            check_against_world(&gb, seed, &columns);
        }
        None => println!("запуск конвейера блоков не удался"),
    }

    unsafe {
        gpu_blocks.destroy(device);
        (v.vkDestroyCommandPool)(device, command_pool, ptr::null());
        (v.vkDestroyDevice)(device, ptr::null());
        (v.vkDestroyInstance)(instance, ptr::null());
    }
}

/// Сверить блоки видеокарты с настоящим генератором чанка.
///
/// `gb` — блоки из `run_blocks`, по 256 на колонку, в порядке `columns`.
/// Колонки обязаны идти построчно по одному чанку: 32 по `x`, потом по `z`,
/// с шагом один блок. Иначе соответствие «колонка → блок чанка» неверно.
fn check_against_world(gb: &[u32], seed: u32, columns: &[(i32, i32)]) {
    use rustcraft_core::world::{gen_terrain_chunk_no_trees, CX, CY, CZ};
    if columns.len() < CX * CZ {
        println!("сверка с миром: мало колонок ({})", columns.len());
        return;
    }
    let (x0, z0) = columns[0];
    let cx = x0 >> 5;
    let cz = z0 >> 5;
    let reference = gen_terrain_chunk_no_trees(cx, cz, seed);

    let mut ok = 0usize;
    let mut first_bad = None;
    for z in 0..CZ {
        for x in 0..CX {
            let i = z * CX + x;
            for y in 0..CY {
                let g = gb[i * CY + y] as u8;
                let c = reference.blocks[(y << 10) | (z << 5) | x];
                if g == c {
                    ok += 1;
                } else if first_bad.is_none() {
                    first_bad = Some((x, y, z, g, c));
                }
            }
        }
    }
    let total = CX * CY * CZ;
    println!("сверка с генератором чанка ({cx}, {cz}): {ok} из {total}");
    if let Some((x, y, z, g, c)) = first_bad {
        println!("первое расхождение с миром: x={x}, y={y}, z={z}, GPU {g}, мир {c}");
    }
}

/// Эталонный расчёт на процессоре — тот же, что делает мир.
///
/// Нужен игре (когда видеокарты нет) и тесту (чтобы сверить результаты).
pub fn compute_cpu(seed: u32, columns: &[(i32, i32)]) -> (Vec<i32>, Vec<[u32; 8]>) {
    let mut heights = Vec::with_capacity(columns.len());
    let mut masks = Vec::with_capacity(columns.len());
    for &(x, z) in columns {
        let h = height_at_seed(x, z, seed).clamp(2, CY as i32 - 40);
        heights.push(h);
        let mut mask = [0u32; 8];
        for y in 0..CY as i32 {
            if y >= 4 && y < h - 4 && cave_at(x, y, z, seed) {
                mask[(y as usize) / 32] |= 1u32 << ((y as usize) % 32);
            }
        }
        masks.push(mask);
    }
    (heights, masks)
}

/// Эталонные блоки на процессоре — то же, что делает `gen_chunk_terrain`.
///
/// Возвращает по 256 номеров блоков на колонку: раскладка как у
/// `run_blocks`. Деревья здесь не учитываются: они ставятся отдельно,
/// поверх поверхности, и в шейдере их нет.
pub fn compute_cpu_blocks(seed: u32, columns: &[(i32, i32)]) -> Vec<u8> {
    let mut out = vec![0u8; columns.len() * CY];
    for (ci, &(x, z)) in columns.iter().enumerate() {
        let h = height_at_seed(x, z, seed).clamp(2, CY as i32 - 40);
        for y in 0..CY as i32 {
            let b = if y > h {
                if h < 26 && y <= 26 {
                    13u8 // вода
                } else {
                    0u8 // воздух
                }
            } else if y == 0 {
                16u8 // постель
            } else if y == h {
                if h <= 27 {
                    5u8 // песок
                } else if h > 52 {
                    17u8 // снег
                } else {
                    1u8 // трава
                }
            } else if y >= h - 3 {
                2u8 // земля
            } else {
                3u8 // камень
            };
            let b = if y >= 4 && y < h - 4 && cave_at(x, y, z, seed) && b != 16 {
                0u8
            } else {
                b
            };
            out[ci * CY + y as usize] = b;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Мелкие обёртки над Vulkan
// ---------------------------------------------------------------------------

fn buffer_info(buf: VkBuffer, size: u64) -> DescriptorBufferInfo {
    DescriptorBufferInfo {
        buffer: buf,
        offset: 0,
        range: size,
    }
}

unsafe fn create_module(device: VkDevice, spirv: &[u8]) -> Option<VkShaderModule> {
    let v = vk::lib()?;
    let mut info: ShaderModuleCreateInfo = std::mem::zeroed();
    info.s_type = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
    info.code_size = spirv.len();
    info.p_code = spirv.as_ptr() as *const u32;
    let mut module = VkShaderModule::NULL;
    let r = (v.vkCreateShaderModule)(
        device,
        &info as *const _ as *const c_void,
        ptr::null(),
        &mut module,
    );
    if r != VK_SUCCESS {
        println!("vkCreateShaderModule: код {r}");
        return None;
    }
    Some(module)
}

unsafe fn create_buffer(
    device: VkDevice,
    physical: VkPhysicalDevice,
    size: u64,
    usage: VkFlags,
) -> Option<(VkBuffer, VkDeviceMemory)> {
    let v = vk::lib()?;
    let mut info: BufferCreateInfo = std::mem::zeroed();
    info.s_type = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
    info.size = size;
    info.usage = usage;
    info.sharing_mode = VK_SHARING_MODE_EXCLUSIVE;
    let mut buf = VkBuffer::NULL;
    if (v.vkCreateBuffer)(
        device,
        &info as *const _ as *const c_void,
        ptr::null(),
        &mut buf,
    ) != VK_SUCCESS
    {
        return None;
    }
    let mut req: MemoryRequirements = std::mem::zeroed();
    (v.vkGetBufferMemoryRequirements)(device, buf, &mut req as *mut _ as *mut c_void);

    // Нужна память, видимая процессору: результат читаем через `vkMapMemory`.
    let ty = find_memory_type(physical, req.memory_type_bits)?;
    let mut alloc: MemoryAllocateInfo = std::mem::zeroed();
    alloc.s_type = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
    alloc.allocation_size = req.size;
    alloc.memory_type_index = ty;
    let mut mem = VkDeviceMemory::NULL;
    if (v.vkAllocateMemory)(
        device,
        &alloc as *const _ as *const c_void,
        ptr::null(),
        &mut mem,
    ) != VK_SUCCESS
    {
        (v.vkDestroyBuffer)(device, buf, ptr::null());
        return None;
    }
    if (v.vkBindBufferMemory)(device, buf, mem, 0) != VK_SUCCESS {
        (v.vkFreeMemory)(device, mem, ptr::null());
        (v.vkDestroyBuffer)(device, buf, ptr::null());
        return None;
    }
    Some((buf, mem))
}

unsafe fn destroy_buffer(device: VkDevice, buf: VkBuffer, mem: VkDeviceMemory) {
    if let Some(v) = vk::lib() {
        (v.vkDestroyBuffer)(device, buf, ptr::null());
        (v.vkFreeMemory)(device, mem, ptr::null());
    }
}

unsafe fn find_memory_type(physical: VkPhysicalDevice, bits: u32) -> Option<u32> {
    let v = vk::lib()?;
    let mut props: PhysicalDeviceMemoryProperties = std::mem::zeroed();
    (v.vkGetPhysicalDeviceMemoryProperties)(physical, &mut props as *mut _ as *mut c_void);
    let want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    for i in 0..props.memory_type_count.min(32) {
        if bits & (1 << i) == 0 {
            continue;
        }
        if props.memory_types[i as usize].property_flags & want == want {
            return Some(i);
        }
    }
    None
}

unsafe fn map(device: VkDevice, mem: VkDeviceMemory, size: u64) -> Option<*mut c_void> {
    let v = vk::lib()?;
    let mut out: *mut c_void = ptr::null_mut();
    let r = (v.vkMapMemory)(device, mem, 0, size, 0, &mut out);
    if r != VK_SUCCESS {
        return None;
    }
    Some(out)
}

unsafe fn unmap(device: VkDevice, mem: VkDeviceMemory) {
    if let Some(v) = vk::lib() {
        (v.vkUnmapMemory)(device, mem);
    }
}
