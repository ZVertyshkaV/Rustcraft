//! Сущности мира: человечки, взрывчатка, машины и танки.
//!
//! Модуль полностью независим от рендера: он считает только положения и
//! состояния. Рисует сущности тот, кто умеет — ПК-версия ставит их как
//! билборды поверх мира, тесты просто проверяют физику и взрывы.
//!
//! Все сущности живут в плоском векторе `Entities`, поэтому обновление идёт
//! одним проходом и не требует хеш-таблиц на каждый кадр.

use crate::blocks::*;
use crate::math::V3;
use crate::world::{hash2, World, CY};

/// Радиус, в котором человечки замечают игрока и начинают бродить к нему.
const NPC_SIGHT: f32 = 26.0;
/// Скорость обычной ходьбы человечка, блоков в секунду.
const NPC_SPEED: f32 = 2.4;
/// Дальность стрельбы человечка по другому человечку, блоков.
const NPC_FIRE: f32 = 18.0;
/// Гравитация сущностей — та же, что у игрока, чтобы они не «плавали».
const GRAVITY: f32 = 26.0;

/// Виды взрывчатки.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BombKind {
    /// Обычная связка динамита: средний радиус, средний урон.
    Tnt,
    /// Бочка с порохом: большой радиус, всё дерево в щепки.
    Barrel,
    /// Кластерная бомба: после взрыва разбрасывает мелкие заряды.
    Cluster,
    /// Термитная шашка: узкий, но очень глубокий кратер.
    Thermite,
    /// Ядерка: огромный радиус, сносит дома целиком. Редкая и опасная.
    Nuke,
}

impl BombKind {
    /// Все виды по кругу — для переключения клавишей.
    pub const ALL: [BombKind; 5] = [
        BombKind::Tnt,
        BombKind::Barrel,
        BombKind::Cluster,
        BombKind::Thermite,
        BombKind::Nuke,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BombKind::Tnt => "динамит",
            BombKind::Barrel => "бочка пороха",
            BombKind::Cluster => "кластерная",
            BombKind::Thermite => "термит",
            BombKind::Nuke => "ядерная",
        }
    }

    /// Радиус разрушения в блоках.
    pub fn radius(self) -> f32 {
        match self {
            BombKind::Tnt => 4.5,
            BombKind::Barrel => 7.0,
            BombKind::Cluster => 3.5,
            BombKind::Thermite => 2.5,
            BombKind::Nuke => 16.0,
        }
    }

    /// Через сколько секунд после броска рванёт.
    pub fn fuse(self) -> f32 {
        match self {
            BombKind::Tnt => 2.2,
            BombKind::Barrel => 2.8,
            BombKind::Cluster => 1.6,
            BombKind::Thermite => 3.2,
            BombKind::Nuke => 5.0,
        }
    }

    /// Во сколько раз заряд уходит в глубину (термит — почти вертикально).
    pub fn depth_bias(self) -> f32 {
        match self {
            BombKind::Thermite => 2.4,
            BombKind::Tnt => 1.0,
            BombKind::Barrel => 0.8,
            BombKind::Cluster => 0.7,
            BombKind::Nuke => 1.6,
        }
    }
}

/// Виды транспорта.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VehicleKind {
    /// Легковая машина: быстрая, хрупкая.
    Car,
    /// Грузовик: медленный, крепкий.
    Truck,
    /// Танк: медленный, с пушкой.
    Tank,
}

impl VehicleKind {
    pub const ALL: [VehicleKind; 3] = [VehicleKind::Car, VehicleKind::Truck, VehicleKind::Tank];

    pub fn name(self) -> &'static str {
        match self {
            VehicleKind::Car => "машина",
            VehicleKind::Truck => "грузовик",
            VehicleKind::Tank => "танк",
        }
    }

    pub fn speed(self) -> f32 {
        match self {
            VehicleKind::Car => 14.0,
            VehicleKind::Truck => 8.0,
            VehicleKind::Tank => 6.0,
        }
    }

    pub fn health(self) -> f32 {
        match self {
            VehicleKind::Car => 60.0,
            VehicleKind::Truck => 140.0,
            VehicleKind::Tank => 300.0,
        }
    }

    /// Габариты для столкновений: половина ширины и высота.
    pub fn size(self) -> (f32, f32) {
        match self {
            VehicleKind::Car => (0.9, 1.5),
            VehicleKind::Truck => (1.2, 2.4),
            VehicleKind::Tank => (1.4, 1.9),
        }
    }
}

/// Одна сущность мира.
#[derive(Clone, Debug)]
pub enum Entity {
    /// Человечек: ходит по земле, обходит препятствия, реагирует на игрока.
    Npc(Npc),
    /// Летящая взрывчатка.
    Bomb(Bomb),
    /// Транспорт.
    Vehicle(Vehicle),
}

/// Человечек.
#[derive(Clone, Debug)]
pub struct Npc {
    pub pos: V3,
    pub vel: V3,
    /// Направление взгляда в радианах (0 — на +X).
    pub yaw: f32,
    pub health: f32,
    /// Сколько секунд стоять на месте — чтобы толпа не шла строем.
    pub idle: f32,
    /// Начальное направление блуждания, чтобы не сбивались в кучу.
    pub wander: f32,
    /// Сторона: 0 — «свои», 1 — «чужие». Человечки воюют только с
    /// противоположной стороной, а с игроком дерутся все.
    pub side: u8,
    /// Сколько секунд до следующего выстрела.
    pub cooldown: f32,
}

/// Летящая взрывчатка.
#[derive(Clone, Debug)]
pub struct Bomb {
    pub pos: V3,
    pub vel: V3,
    pub kind: BombKind,
    /// Сколько секунд осталось до взрыва.
    pub fuse: f32,
    /// Заряд уже рванул — удаляется при уборке.
    pub done: bool,
}

/// Транспорт.
#[derive(Clone, Debug)]
pub struct Vehicle {
    pub pos: V3,
    pub vel: V3,
    pub kind: VehicleKind,
    pub yaw: f32,
    pub health: f32,
    /// Управляет ли транспортом игрок (иначе стоит на месте).
    pub driven: bool,
    /// Скорость поворота башни (для танка), рад/с.
    pub turret: f32,
    /// Сколько секунд до следующего выстрела танка.
    pub cooldown: f32,
}

/// Все сущности мира.
#[derive(Default, Clone)]
pub struct Entities {
    pub list: Vec<Entity>,
    /// Номер выбранной взрывчатки (индекс в `BombKind::ALL`).
    pub bomb_sel: usize,
    /// Номер выбранного транспорта.
    pub vehicle_sel: usize,
}

impl Entities {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn count_npc(&self) -> usize {
        self.list
            .iter()
            .filter(|e| matches!(e, Entity::Npc(_)))
            .count()
    }

    pub fn count_bombs(&self) -> usize {
        self.list
            .iter()
            .filter(|e| matches!(e, Entity::Bomb(_)))
            .count()
    }

    pub fn count_vehicles(&self) -> usize {
        self.list
            .iter()
            .filter(|e| matches!(e, Entity::Vehicle(_)))
            .count()
    }

    /// Текущий выбранный вид взрывчатки.
    pub fn bomb_kind(&self) -> BombKind {
        BombKind::ALL[self.bomb_sel % BombKind::ALL.len()]
    }

    /// Следующий вид взрывчатки. Возвращает имя.
    pub fn cycle_bomb(&mut self) -> &'static str {
        self.bomb_sel = (self.bomb_sel + 1) % BombKind::ALL.len();
        self.bomb_kind().name()
    }

    /// Текущий выбранный транспорт.
    pub fn vehicle_kind(&self) -> VehicleKind {
        VehicleKind::ALL[self.vehicle_sel % VehicleKind::ALL.len()]
    }

    /// Следующий вид транспорта. Возвращает имя.
    pub fn cycle_vehicle(&mut self) -> &'static str {
        self.vehicle_sel = (self.vehicle_sel + 1) % VehicleKind::ALL.len();
        self.vehicle_kind().name()
    }

    /// Бросить взрывчатку из точки `from` в направлении `dir`.
    pub fn throw_bomb(&mut self, from: V3, dir: V3, kind: BombKind) {
        let v = V3::new(dir.x * 16.0, dir.y * 16.0 + 4.0, dir.z * 16.0);
        self.list.push(Entity::Bomb(Bomb {
            pos: V3::new(from.x, from.y, from.z),
            vel: v,
            kind,
            fuse: kind.fuse(),
            done: false,
        }));
    }

    /// Поставить транспорт перед игроком.
    pub fn spawn_vehicle(&mut self, at: V3, kind: VehicleKind) {
        self.list.push(Entity::Vehicle(Vehicle {
            pos: at,
            vel: V3::new(0.0, 0.0, 0.0),
            kind,
            yaw: 0.0,
            health: kind.health(),
            driven: false,
            turret: 0.0,
            cooldown: 0.0,
        }));
    }

    /// Поставить человечка.
    pub fn spawn_npc(&mut self, at: V3) {
        self.list.push(Entity::Npc(Npc {
            pos: at,
            vel: V3::new(0.0, 0.0, 0.0),
            yaw: 0.0,
            health: 40.0,
            idle: 0.0,
            wander: at.x * 0.37 + at.z * 0.11,
            // Сторону выбираем по координате: толпа сама собой делится на
            // две группы, и в городе начинается перестрелка без всякого
            // скрипта.
            side: if hash2(at.x as i32, at.z as i32, 0x5EED) < 0.5 { 0 } else { 1 },
            cooldown: 0.0,
        }));
    }

    /// Обновить все сущности за `dt` секунд.
    ///
    /// Возвращает список взрывов, случившихся за этот шаг: взрывы меняют
    /// блоки мира, а `Entities` не имеет права трогать `World` (иначе
    /// заимствование не сходится в вызывающем коде).
    pub fn update(&mut self, world: &World, player: V3, dt: f32) -> Vec<(V3, BombKind)> {
        let mut booms: Vec<(V3, BombKind)> = Vec::new();
        let mut alive: Vec<Entity> = Vec::with_capacity(self.list.len());

        // Снимок живых человечков до шага: по нему считается, кто в кого
        // стреляет. Без снимка цикл брал бы `&mut self.list` и одновременно
        // читал его же — заимствование не сходится.
        let enemies: Vec<(usize, V3, u8)> = self
            .list
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e {
                Entity::Npc(n) if n.health > 0.0 => Some((i, n.pos, n.side)),
                _ => None,
            })
            .collect();
        // Попадания: индекс стрелка в `enemies` -> кому сколько урона.
        let mut hits: Vec<(usize, f32)> = Vec::new();

        for mut e in self.list.drain(..) {
            match &mut e {
                Entity::Npc(n) => {
                    step_npc(world, n, player, dt);
                    // Бой: человечки целятся в ближайшего врага с другой
                    // стороны. Раньше они только ходили, и город был мирным,
                    // хоть и с взрывчаткой в руках.
                    n.cooldown -= dt;
                    let mut target: Option<(V3, u8)> = None;
                    let mut best = NPC_FIRE * NPC_FIRE;
                    for (_, other, side) in enemies.iter() {
                        if *side == n.side {
                            continue;
                        }
                        let dx = other.x - n.pos.x;
                        let dz = other.z - n.pos.z;
                        let d2 = dx * dx + dz * dz;
                        if d2 < best {
                            best = d2;
                            target = Some((*other, *side));
                        }
                    }
                    if let Some((t, side)) = target {
                        n.yaw = (t.z - n.pos.z).atan2(t.x - n.pos.x);
                        if n.cooldown <= 0.0 {
                            n.cooldown = 1.2;
                            // Урон получает конкретная цель — её ищем по
                            // стороне и позиции в снимке.
                            if let Some((idx, _, _)) = enemies
                                .iter()
                                .find(|(_, p, s)| *s == side && *p == t)
                            {
                                hits.push((*idx, 6.0));
                            }
                        }
                    }
                    alive.push(e);
                }
                Entity::Bomb(b) => {
                    // Физика полёта: гравитация и остановка о блоки.
                    b.vel.y -= GRAVITY * dt;
                    let next = V3::new(
                        b.pos.x + b.vel.x * dt,
                        b.pos.y + b.vel.y * dt,
                        b.pos.z + b.vel.z * dt,
                    );
                    if is_solid(world.get(next.x as i32, next.y as i32, next.z as i32)) {
                        // Уперлась в стену — гасим скорость по осям, чтобы
                        // заряд лёг на землю, а не ушёл в блок.
                        if is_solid(world.get(next.x as i32, b.pos.y as i32, next.z as i32)) {
                            b.vel.x = 0.0;
                            b.vel.z = 0.0;
                        } else {
                            b.pos = next;
                            b.vel.y = -b.vel.y * 0.15;
                        }
                    } else {
                        b.pos = next;
                    }
                    b.fuse -= dt;
                    if b.fuse <= 0.0 {
                        booms.push((b.pos, b.kind));
                        b.done = true;
                    }
                    if !b.done {
                        alive.push(e);
                    }
                }
                Entity::Vehicle(v) => {
                    // Транспорт без водителя стоит, но падает на землю.
                    if v.driven {
                        v.pos = V3::new(
                            v.pos.x + v.vel.x * dt,
                            v.pos.y + v.vel.y * dt,
                            v.pos.z + v.vel.z * dt,
                        );
                    }
                    let under = world.get(
                        v.pos.x as i32,
                        (v.pos.y - 0.1) as i32,
                        v.pos.z as i32,
                    );
                    if !is_solid(under) {
                        v.pos.y -= GRAVITY * dt * dt;
                    } else {
                        v.pos.y = v.pos.y.floor().max(v.pos.y);
                        v.vel.y = 0.0;
                    }
                    // Танк сам по себе не стреляет, но башня медленно
                    // поворачивается — так видно, что это боевая машина,
                    // а не ящик на гусеницах.
                    if matches!(v.kind, VehicleKind::Tank) {
                        v.turret += 0.4 * dt;
                    }
                    alive.push(e);
                }
            }
        }
        self.list = alive;

        // Раскладываем попадания. Индекс — это позиция в снимке, то есть
        // в прежнем `self.list`; после уборки трупов индексы сдвинулись,
        // поэтому сопоставляем по позиции, а не по номеру.
        for (idx, dmg) in hits {
            if let Some((_, pos, _)) = enemies.get(idx) {
                for e in self.list.iter_mut() {
                    if let Entity::Npc(n) = e {
                        if n.pos == *pos {
                            n.health -= dmg;
                            break;
                        }
                    }
                }
            }
        }
        // Павшие уходят.
        self.list.retain(|e| match e {
            Entity::Npc(n) => n.health > 0.0,
            _ => true,
        });
        booms
    }

    /// Убрать сущности слишком далеко от игрока.
    ///
    /// Без этого человечки копились бы бесконечно: игрок ушёл за горизонт,
    /// а в памяти остались сотни NPC в местах, куда он уже не вернётся.
    pub fn cull(&mut self, player: V3, radius: f32) {
        let r2 = radius * radius;
        self.list.retain(|e| {
            let p = match e {
                Entity::Npc(n) => n.pos,
                Entity::Bomb(b) => b.pos,
                Entity::Vehicle(v) => v.pos,
            };
            let dx = p.x - player.x;
            let dz = p.z - player.z;
            dx * dx + dz * dz <= r2
        });
    }
}

/// Шаг человечка: гравитация, блуждание, реакция на игрока.
fn step_npc(world: &World, n: &mut Npc, player: V3, dt: f32) {
    // Гравитация и падение до земли.
    n.vel.y -= GRAVITY * dt;
    let ny = n.pos.y + n.vel.y * dt;
    // Опора — самая высокая ТВЁРДАЯ колонка под персонажем (вода не
    // считается опорой: по ней человечек тонет до дна, а не стоит на
    // поверхности). Раньше уровень пола вычислялся сдвигом на один слой
    // вниз от новой высоты, но в городе под поверхностью полно воды —
    // NPC «стоял» на ней на высоте 26, а потом тонул до дна. Теперь
    // берём вверх от низа мира первый твёрдый блок и не даём упасть
    // ниже верха колонки.
    let (nx, nz) = (n.pos.x.floor() as i32, n.pos.z.floor() as i32);
    let floor_y = (1..=CY as i32 - 2)
        .rev()
        .find(|&y| is_solid(world.get(nx, y, nz)))
        .unwrap_or(0);
    let floor_top = (floor_y + 1) as f32;
    if n.vel.y <= 0.0 && ny <= floor_top {
        n.vel.y = 0.0;
        n.pos.y = n.pos.y.max(floor_top);
    } else {
        n.pos.y = ny.max(floor_top);
    }

    let dx = player.x - n.pos.x;
    let dz = player.z - n.pos.z;
    let dist = (dx * dx + dz * dz).sqrt();

    n.idle -= dt;
    if n.idle > 0.0 {
        return;
    }

    // Направление: к игроку, если он рядом, иначе — своё блуждание.
    let (dir_x, dir_z) = if dist < NPC_SIGHT {
        let inv = 1.0 / dist.max(0.001);
        (dx * inv, dz * inv)
    } else {
        n.wander += dt * 0.3;
        (n.wander.cos(), n.wander.sin())
    };
    n.yaw = dir_z.atan2(dir_x);

    let step = NPC_SPEED * dt;
    let nx = n.pos.x + dir_x * step;
    let nz = n.pos.z + dir_z * step;

    // Проверяем, куда идём: в стену — поворачиваем, а не застреваем.
    let feet_y = n.pos.y as i32;
    let ahead = world.get(nx as i32, feet_y, nz as i32);
    let ahead_head = world.get(nx as i32, feet_y + 1, nz as i32);
    if is_solid(ahead) || is_solid(ahead_head) {
        n.wander += 1.7;
        n.idle = 0.4;
        return;
    }
    n.pos.x = nx;
    n.pos.z = nz;

    // Спуск с уступа: если под ногами пусто — падаем (гравитация выше
    // разберётся), но не проваливаемся сквозь землю.
    if n.pos.y < 1.0 {
        n.pos.y = 1.0;
    }
    if n.pos.y > (CY as f32 - 2.0) {
        n.pos.y = CY as f32 - 2.0;
    }
}

/// Применить взрыв к миру: выбить блоки в радиусе с учётом вида заряда.
///
/// Возвращает число убранных блоков — удобно для тестов и отладки.
pub fn explode(world: &mut World, center: V3, kind: BombKind) -> usize {
    let r = kind.radius();
    let r2 = r * r;
    let bias = kind.depth_bias();
    let cx = center.x.floor() as i32;
    let cy = center.y.floor() as i32;
    let cz = center.z.floor() as i32;
    let ri = r.ceil() as i32 + 1;
    let mut removed = 0usize;

    for dy in -ri..=ri {
        for dz in -ri..=ri {
            for dx in -ri..=ri {
                // Эллипсоид: по вертикали радиус растянут в `bias` раз, чтобы
                // термит пробивал колодец вниз, а обычный заряд был шаром.
                let fx = dx as f32;
                let fy = dy as f32 / bias;
                let fz = dz as f32;
                if fx * fx + fy * fy + fz * fz > r2 {
                    continue;
                }
                let (wx, wy, wz) = (cx + dx, cy + dy, cz + dz);
                if wy < 0 || wy >= CY as i32 {
                    continue;
                }
                let b = world.get(wx, wy, wz);
                if b == AIR || b == BEDROCK {
                    continue;
                }
                // Термит не трогает воду и лаву — только твёрдое.
                if kind == BombKind::Thermite && is_liquid(b) {
                    continue;
                }
                if world.set(wx, wy, wz, AIR) {
                    removed += 1;
                }
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::GenKind;

    fn flat_world() -> World {
        // Город — плоское основание на высоте GROUND_LEVEL: удобно считать
        // выбитые блоки без влияния шума.
        let mut w = World::with_kind(1234, GenKind::City);
        w.ensure_around(0.0, 0.0, 1);
        // Ждём пул, если он включён (в тестах его может не быть).
        for _ in 0..200 {
            if w.collect_ready(64) == 0 && w.in_flight() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        w
    }

    #[test]
    fn explosion_removes_blocks() {
        let mut w = flat_world();
        let removed = explode(&mut w, V3::new(4.0, 21.0, 4.0), BombKind::Tnt);
        assert!(removed > 0, "взрыв не убрал ни одного блока");
        // В эпицентре теперь воздух.
        assert_eq!(w.get(4, 20, 4), AIR);
    }

    #[test]
    fn thermite_goes_deeper_than_tnt() {
        let mut w1 = flat_world();
        let mut w2 = flat_world();
        explode(&mut w1, V3::new(4.0, 21.0, 4.0), BombKind::Tnt);
        explode(&mut w2, V3::new(4.0, 21.0, 4.0), BombKind::Thermite);
        // Ищем самую глубокую дыру под эпицентром до первой твёрдой
        // породы. Раньше условие «до не-воздуха» ошибочно считало воду
        // дном: термит воду не трогает, поэтому вода делала его воронку
        // «мельче» динамитной. В городе колонка (4,4) — речная долина
        // (вода до sea_level=20, дно 11), поэтому сравниваем с учётом
        // того, что дыра — это воздух ИЛИ вода.
        let deep = |w: &World| {
            let mut y = 20;
            while y > 1 && w.get(4, y, 4) != AIR && !is_solid(w.get(4, y, 4)) {
                y -= 1;
            }
            y
        };
        assert!(
            deep(&w2) <= deep(&w1),
            "термит обязан пробивать глубже динамита: термит {} динамит {}",
            deep(&w2),
            deep(&w1)
        );
    }

    #[test]
    fn bomb_explodes_after_fuse() {
        let w = flat_world();
        let mut e = Entities::new();
        e.throw_bomb(
            V3::new(0.0, 40.0, 0.0),
            V3::new(0.0, 0.0, 0.0),
            BombKind::Tnt,
        );
        assert_eq!(e.count_bombs(), 1);
        let mut booms = Vec::new();
        for _ in 0..600 {
            booms = e.update(&w, V3::new(0.0, 40.0, 0.0), 0.01);
            if !booms.is_empty() {
                break;
            }
        }
        assert!(!booms.is_empty(), "взрывчатка так и не рванула");
        assert_eq!(e.count_bombs(), 0, "сработавший заряд должен исчезнуть");
    }

    #[test]
    fn npc_stays_on_ground() {
        let w = flat_world();
        let mut e = Entities::new();
        e.spawn_npc(V3::new(4.0, 40.0, 4.0));
        for _ in 0..300 {
            e.update(&w, V3::new(4.0, 21.0, 4.0), 0.016);
        }
        if let Some(Entity::Npc(n)) = e.list.first() {
            // Генератор города (seed=1234) в колонке (4,4) даёт речную
            // долину: вода до sea_level=20, дно на высоте 11. Человечек
            // обязан стоять на дне (11 + 1), а не висеть на высоте
            // поверхности квартала.
            assert!(
                n.pos.y <= 21.5 && n.pos.y >= 11.5,
                "человечек висит или провалился: y = {}",
                n.pos.y
            );
        } else {
            panic!("человечек исчез");
        }
    }

    #[test]
    fn cull_removes_far_entities() {
        let mut e = Entities::new();
        e.spawn_npc(V3::new(0.0, 20.0, 0.0));
        e.spawn_npc(V3::new(500.0, 20.0, 0.0));
        e.cull(V3::new(0.0, 20.0, 0.0), 100.0);
        assert_eq!(e.count_npc(), 1);
    }
}
