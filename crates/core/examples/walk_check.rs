use rustcraft_core::player::Player;
use rustcraft_core::world::World;

fn main() {
    let mut w = World::new(777);
    let sp = Player::spawn_for(&w);
    let mut p = Player::new(sp);
    let mut prev = p.pos.y;
    for i in 0..40 {
        p.update(&w, 1.0 / 60.0, [0.0, 1.0], false, false);
        println!("{i:2}: y={:.4} dy={:+.4} z={:.3} ground={}", p.pos.y, p.pos.y - prev, p.pos.z, p.on_ground);
        prev = p.pos.y;
    }
}
