// Проверка раскладки структур Vulkan: смещения полей должны совпадать
// со спецификацией, иначе драйвер читает мусор.

#[allow(dead_code)]
pub fn report() {
    use crate::vk::*;
    println!("ImageCreateInfo = {} байт", std::mem::size_of::<ImageCreateInfo>());
    let v: ImageCreateInfo = unsafe { std::mem::zeroed() };
    let base = &v as *const _ as usize;
    macro_rules! off {
        ($f:ident) => {
            (&v.$f as *const _ as usize) - base
        };
    }
    println!("  s_type {}", off!(s_type));
    println!("  p_next {}", off!(p_next));
    println!("  flags {}", off!(flags));
    println!("  image_type {}", off!(image_type));
    println!("  format {}", off!(format));
    println!("  extent {}", off!(extent));
    println!("  mip_levels {}", off!(mip_levels));
    println!("  array_layers {}", off!(array_layers));
    println!("  samples {}", off!(samples));
    println!("  tiling {}", off!(tiling));
    println!("  usage {}", off!(usage));
    println!("  sharing_mode {}", off!(sharing_mode));
    println!("  queue_family_index_count {}", off!(queue_family_index_count));
    println!("  p_queue_family_indices {}", off!(p_queue_family_indices));
    println!("  initial_layout {}", off!(initial_layout));
}
