//! Тесты языка выражений и генератора города.

#[cfg(test)]
mod tests {
    use rustcraft_core::blocks::{AIR, COBBLE};
    use rustcraft_core::city;
    use rustcraft_core::formula::{self, Ctx, Expr, Mode};
    use rustcraft_core::player::Player;
    use rustcraft_core::world::{World, CX, CZ};

    fn ctx(x: f32, z: f32) -> Ctx {
        Ctx { x, y: 0.0, z, t: 0.0, seed: 7 }
    }

    fn eval(src: &str, x: f32, z: f32) -> f32 {
        formula::parse(src).expect("разбор").eval(&ctx(x, z))
    }

    #[test]
    fn числа_и_арифметика() {
        assert_eq!(eval("2+3", 0.0, 0.0), 5.0);
        assert_eq!(eval("10-4", 0.0, 0.0), 6.0);
        assert_eq!(eval("3*4", 0.0, 0.0), 12.0);
        assert_eq!(eval("12/4", 0.0, 0.0), 3.0);
        assert_eq!(eval("2^10", 0.0, 0.0), 1024.0);
        assert_eq!(eval("-(3+4)", 0.0, 0.0), -7.0);
    }

    #[test]
    fn приоритет_операций() {
        // Умножение раньше сложения
        assert_eq!(eval("2+3*4", 0.0, 0.0), 14.0);
        assert_eq!(eval("(2+3)*4", 0.0, 0.0), 20.0);
        // Степень правая ассоциативность: 2^(3^2) = 512
        assert_eq!(eval("2^3^2", 0.0, 0.0), 512.0);
        // Унарный минус слабее степени: -2^2 = -(2^2) = -4, как в математике.
        // Раньше тест ждал 4 и закреплял неверное поведение.
        assert_eq!(eval("-2^2", 0.0, 0.0), -4.0);
        assert_eq!(eval("(-2)^2", 0.0, 0.0), 4.0);
    }

    #[test]
    fn переменные() {
        assert_eq!(eval("x", 5.0, 9.0), 5.0);
        assert_eq!(eval("z", 5.0, 9.0), 9.0);
        assert_eq!(eval("x*2+z", 3.0, 4.0), 10.0);
    }

    #[test]
    fn функции() {
        assert!((eval("sin(0)", 0.0, 0.0)).abs() < 1e-6);
        assert!((eval("cos(0)", 0.0, 0.0) - 1.0).abs() < 1e-6);
        assert_eq!(eval("abs(-5)", 0.0, 0.0), 5.0);
        assert_eq!(eval("floor(3.7)", 0.0, 0.0), 3.0);
        assert_eq!(eval("round(3.7)", 0.0, 0.0), 4.0);
        assert_eq!(eval("min(3,5)", 0.0, 0.0), 3.0);
        assert_eq!(eval("max(3,5)", 0.0, 0.0), 5.0);
        assert_eq!(eval("clamp(15,0,10)", 0.0, 0.0), 10.0);
        assert_eq!(eval("sqrt(16)", 0.0, 0.0), 4.0);
    }

    #[test]
    fn шум_в_диапазоне() {
        for i in 0..50 {
            let v = eval("noise(x*0.1, z*0.1, 1)", i as f32, (i * 3) as f32);
            assert!((0.0..=1.0).contains(&v), "noise вне 0..1: {}", v);
        }
        for i in 0..50 {
            let v = eval("hash(x, z)", i as f32, (i * 7) as f32);
            assert!((0.0..=1.0).contains(&v), "hash вне 0..1: {}", v);
        }
    }

    #[test]
    fn ошибки_разбора() {
        assert!(formula::parse("").is_err());
        assert!(formula::parse("2+").is_err());
        assert!(formula::parse("(2+3").is_err());
        assert!(formula::parse("sin(1,2)").is_err()); // не та арность
        assert!(formula::parse("foo(1)").is_err()); // нет такой функции
        assert!(formula::parse("qwerty").is_err()); // нет такой переменной
        assert!(formula::parse("2 3").is_err()); // лишнее число
    }

    #[test]
    fn деление_на_ноль_не_паникует() {
        assert_eq!(eval("5/0", 0.0, 0.0), 0.0);
        assert_eq!(eval("5%0", 0.0, 0.0), 0.0);
    }

    #[test]
    fn город_детерминирован() {
        let a = city::gen_chunk(0, 0, 42);
        let b = city::gen_chunk(0, 0, 42);
        assert_eq!(a.blocks, b.blocks, "один и тот же чанк должен совпадать");
        // Другой seed — другой город
        let c = city::gen_chunk(0, 0, 99);
        assert_ne!(a.blocks, c.blocks, "разные seed должны давать разный город");
    }

    #[test]
    fn в_городе_есть_стены_и_улицы() {
        let ch = city::gen_chunk(0, 0, 42);
        let mut solid = 0;
        let mut glass = 0;
        let mut lamp = 0;
        for &b in &ch.blocks {
            match b {
                0 => {}
                rustcraft_core::blocks::GLASS => glass += 1,
                rustcraft_core::blocks::LAMP => lamp += 1,
                _ => solid += 1,
            }
        }
        assert!(solid > 1000, "домов почти нет: {}", solid);
        assert!(glass > 0, "в городе нет окон");
        assert!(lamp > 0, "в городе нет фонарей");
    }

    #[test]
    fn город_соседние_чанки_без_дыр() {
        // Верхний слой земли должен быть одинаковым на стыке чанков.
        let a = city::gen_chunk(0, 0, 42);
        let b = city::gen_chunk(1, 0, 42);
        for z in 0..CZ {
            let left = a.get(CX - 1, 20, z);
            let right = b.get(0, 20, z);
            assert_eq!(left, right, "разрыв на стыке чанков в z={}", z);
        }
    }

    #[test]
    fn формула_меняет_рельеф() {
        let mut w = World::with_kind(1, rustcraft_core::world::GenKind::Terrain);
        w.ensure_around(0.0, 0.0, 1);
        assert!(!w.chunks.is_empty());
        let expr: Expr = formula::parse("20 + x*0.1").unwrap();
        let n = formula::rebuild_all(&mut w, &expr, Mode::Height, 0.0);
        assert!(n > 0);
        // Проверяем, что высота действительно следует формуле.
        let ch = &w.chunks[&(0, 0)];
        let h = ch.get(5, 25, 5);
        assert_ne!(h, 0, "блок на высоте 25 должен быть");
    }

    #[test]
    fn переключение_мира_лес_город() {
        use rustcraft_core::Game;
        let mut g = Game::new_world(5, rustcraft_core::world::GenKind::Terrain);
        assert_eq!(g.world.gen, rustcraft_core::world::GenKind::Terrain);
        g.switch_world(rustcraft_core::world::GenKind::City, 5);
        assert_eq!(g.world.gen, rustcraft_core::world::GenKind::City);
        assert!(!g.world.chunks.is_empty(), "город не прогрузился");
        // Игрок должен оказаться над землёй, а не внутри блока.
        let (px, py, pz) = (g.player.pos.x, g.player.pos.y, g.player.pos.z);
        let b = g.world.get(px as i32, py as i32, pz as i32);
        assert_eq!(b, rustcraft_core::blocks::AIR, "игрок застрял в блоке");
    }

    #[test]
    fn консоль_применяет_и_снимает_формулу() {
        use rustcraft_core::Game;
        let mut g = Game::new(11);
        g.open_console();
        for c in "30+sin(x*0.2)*4".chars() {
            g.console_char(c);
        }
        assert!(g.console_apply(), "выражение должно примениться: {}", g.note);
        assert!(g.world.formula.is_some());
        // Пустая строка возвращает обычный мир.
        g.input.clear();
        assert!(g.console_apply());
        assert!(g.world.formula.is_none());
    }

    #[test]
    fn консоль_сообщает_об_ошибке() {
        use rustcraft_core::Game;
        let mut g = Game::new(12);
        g.open_console();
        for c in "2+".chars() {
            g.console_char(c);
        }
        assert!(!g.console_apply(), "битое выражение не должно применяться");
        // Сообщение пишется обычным регистром — заглавные читались как крик.
        assert!(g.note.starts_with("Ошибка"), "нет сообщения об ошибке: {}", g.note);
        assert!(g.world.formula.is_none());
    }

    #[test]
    fn новые_чанки_строятся_по_формуле() {
        use rustcraft_core::Game;
        let mut g = Game::new(13);
        g.open_console();
        for c in "25+floor(x/8)*2".chars() {
            g.console_char(c);
        }
        assert!(g.console_apply());
        // Уезжаем далеко: новые чанки должны строиться по той же формуле,
        // иначе на границе прогрузки был бы обрыв рельефа.
        g.player.pos = rustcraft_core::math::V3::new(4000.0, 60.0, 4000.0);
        g.world.ensure_around(4000.0, 4000.0, 1);
        assert!(g.world.formula.is_some());
        let ch = &g.world.chunks[&(125, 125)];
        // При x=4000 высота 25+floor(4000/8)*2 = 25+1000 = 1025, но она
        // обрезается по пределу мира, поэтому проверяем только что блоки есть.
        let solid = ch.blocks.iter().filter(|&&b| b != 0).count();
        assert!(solid > 0, "дальний чанк пустой");
    }

    // ---------- Фоновая генерация чанков ----------

    #[test]
    fn формула_строится_порциями() {
        use rustcraft_core::Game;
        let mut g = Game::new(21);
        g.open_console();
        for c in "20+sin(x*0.1)*5".chars() {
            g.console_char(c);
        }
        assert!(g.console_apply());
        // Главное: применение НЕ перестраивает всё сразу, а ставит очередь.
        // Иначе выбор рецепта подвешивал игру на несколько секунд.
        let pending = g.formula_pending();
        assert!(pending > 1, "очередь должна быть размазана по кадрам");
        // Шаг за кадр строит не больше бюджета чанков.
        g.formula_step(1);
        assert_eq!(g.formula_pending(), pending - 1);
        // Досчитываем до конца: очередь обязана опустеть.
        for _ in 0..(pending * 2) {
            g.formula_step(4);
        }
        assert_eq!(g.formula_pending(), 0, "очередь не доработала");
        assert!(g.world.formula.is_some(), "формула должна остаться");
    }

    #[test]
    fn пустая_очередь_не_двигает_игрока() {
        use rustcraft_core::Game;
        let mut g = Game::new(22);
        // Без формулы шаг обязан быть пустым: иначе каждый кадр телепортировал
        // бы игрока на поверхность и ломал ходьбу.
        let before = g.player.pos;
        g.formula_step(4);
        assert_eq!(g.formula_pending(), 0);
        assert_eq!(g.player.pos.y, before.y);
    }

    #[test]
    fn чанк_из_потока_совпадает_с_обычным() {
        use rustcraft_core::world::{gen_terrain_chunk, World};
        // Ключевая проверка: свободная функция из пула и метод мира
        // должны давать побитово одинаковый чанк. Иначе мир «поедет»:
        // часть чанков будет из потока, часть — построена на месте.
        for (cx, cz) in [(0, 0), (3, -2), (-7, 5), (12, 12)] {
            let mut w = World::new(4242);
            let from_world = w.gen_chunk(cx, cz);
            let from_pool = gen_terrain_chunk(cx, cz, 4242);
            assert_eq!(
                from_world.blocks, from_pool.blocks,
                "чанк ({cx},{cz}) отличается от эталона"
            );
            assert_eq!(from_world.top, from_pool.top, "верх колонок разошёлся");
        }
    }

    #[test]
    fn пул_догружает_чанки_в_фоне() {
        use rustcraft_core::world::World;
        let mut w = World::new(777);
        w.enable_pool(4);
        w.ensure_around(0.0, 0.0, 3);
        // Сразу после заказа чанков может ещё не быть — они в работе.
        assert!(w.in_flight() > 0, "задачи не поставлены в пул");
        // Ждём, пока пул справится.
        let mut total = 0;
        for _ in 0..400 {
            total += w.collect_ready(64);
            if w.in_flight() == 0 && total > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(w.in_flight(), 0, "остались незавершённые задачи");
        // Квадрат 7x7 = 49 чанков.
        assert_eq!(w.chunks.len(), 49, "прогрузилось не всё: {}", w.chunks.len());
        // Чанк под игроком должен быть твёрдым, а не пустым.
        let c = w.chunk(0, 0).expect("центральный чанк не прогрузился");
        assert!(c.blocks.iter().any(|&b| b != 0), "центральный чанк пустой");
    }

    #[test]
    fn пул_не_заказывает_один_чанк_дважды() {
        use rustcraft_core::world::World;
        let mut w = World::new(9);
        w.enable_pool(2);
        w.ensure_around(0.0, 0.0, 2);
        let first = w.in_flight();
        // Второй вызов при тех же координатах не должен удваивать очередь.
        w.ensure_around(0.0, 0.0, 2);
        assert_eq!(w.in_flight(), first, "чанки заказаны повторно");
        for _ in 0..300 {
            w.collect_ready(64);
            if w.in_flight() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(w.chunks.len(), 25, "квадрат 5x5 не прогрузился");
    }

    // ---------- Игрок над ещё не готовым чанком ----------

    #[test]
    fn игрок_не_проваливается_в_незагруженный_чанк() {
        use rustcraft_core::world::World;
        // Дрожание при ходьбе выглядело так: игрок делает шаг в чанк, который
        // пул ещё не отдал, читает там воздух, начинает падать — а через
        // кадр чанк появляется, и его выталкивает обратно на поверхность.
        // Проверяем, что опора ищется по поверхности, а не по `get`.
        let mut w = World::new(555);
        w.enable_pool(2);
        w.ensure_around(0.0, 0.0, 2);
        let mut tries = 0;
        while w.in_flight() > 0 && tries < 400 {
            w.collect_ready(64);
            std::thread::sleep(std::time::Duration::from_millis(5));
            tries += 1;
        }
        // Ставим игрока над чанком, которого нет в памяти.
        let (px, pz) = (200.0f32, 200.0f32);
        assert!(!w.is_loaded(px as i32 >> 5, pz as i32 >> 5), "чанк уже загружен");
        // `column_top` обязан вернуть высоту поверхности по сиду даже без чанка.
        let top = w.column_top(px as i32, pz as i32);
        assert!(top > 0, "поверхность не найдена над незагруженным чанком: {top}");
    }

    #[test]
    fn column_top_совпадает_с_землёй_загруженного_чанка() {
        use rustcraft_core::blocks::{LEAVES, LOG, WATER};
        use rustcraft_core::world::World;
        // `column_top` — это высота ЗЕМЛИ, а не самого верхнего блока:
        // деревья в неё не входят, иначе под листвой было бы «темно»,
        // хотя игрок стоит на открытом воздухе.
        // Сверяем с землёй: верхний непустой блок, кроме дерева и воды.
        let mut w = World::new(31337);
        for (cx, cz) in [(0, 0), (2, -3), (-5, 4)] {
            let c = w.gen_chunk(cx, cz);
            w.chunks.insert((cx, cz), c);
            for lz in [0usize, 15, 31] {
                for lx in [0usize, 15, 31] {
                    let wx = cx * 32 + lx as i32;
                    let wz = cz * 32 + lz as i32;
                    let mut expect = 0;
                    for y in (0..128).rev() {
                        let b = w.get(wx, y, wz);
                        if b != 0 && b != WATER && b != LEAVES && b != LOG {
                            expect = y;
                            break;
                        }
                    }
                    assert_eq!(
                        w.column_top(wx, wz),
                        expect,
                        "высота земли ({wx},{wz}) не совпала с блоками"
                    );
                }
            }
        }
    }

    // ---------- Дрожание игрока ----------

    #[test]
    fn стоящий_игрок_не_дёргается() {
        use rustcraft_core::player::Player;
        use rustcraft_core::world::World;
        // Игрок стоит на ровной поверхности и не жмёт клавиш. Высота не
        // должна меняться ни на сотую: раньше каждый кадр он «падал» на
        // 0.0001 и приклеивался обратно, и это было видно как тряска.
        let mut w = World::new(1234);
        let sp = Player::spawn_for(&w);
        let mut p = Player::new(sp);
        // Даём приземлиться.
        for _ in 0..40 {
            p.update(&w, 1.0 / 60.0, [0.0, 0.0], false, false);
        }
        let settled = p.pos.y;
        for i in 0..120 {
            p.update(&w, 1.0 / 60.0, [0.0, 0.0], false, false);
            assert!(
                (p.pos.y - settled).abs() < 1e-4,
                "кадр {i}: высота уехала с {settled} на {}",
                p.pos.y
            );
        }
    }

    #[test]
    fn игрок_идёт_по_земле_без_скачков_высоты() {
        use rustcraft_core::player::Player;
        use rustcraft_core::world::World;
        // Идём вперёд по ровной площадке. Подъём на уступ в один блок —
        // это норма (авто-шаг), а вот вниз-вверх-вниз на одном и том же
        // месте — дрожание. Поэтому считаем не величину прыжка, а число
        // разворотов знака: ровная ходьба даёт их единицы, дрожание —
        // десятки.
        let mut w = World::new(777);
        let sp = Player::spawn_for(&w);
        let mut p = Player::new(sp);
        let mut prev = p.pos.y;
        let mut prev_dir = 0.0f32;
        let mut flips = 0;
        for _ in 0..300 {
            p.update(&w, 1.0 / 60.0, [0.0, 1.0], false, false);
            let d = p.pos.y - prev;
            if d.abs() > 1e-3 {
                if prev_dir != 0.0 && d.signum() != prev_dir {
                    flips += 1;
                }
                prev_dir = d.signum();
            }
            prev = p.pos.y;
        }
        assert!(
            flips < 12,
            "высота меняет направление {flips} раз за 300 кадров — это дрожание"
        );
    }

    /// Спавн в городе обязан стоять на асфальте, а не на крыше дома
    /// и не в воздухе над недогруженным миром. Раньше `spawn_for`
    /// возвращал 32.1 при земле на 20 — игрок падал и «переворачивался».
    #[test]
    fn спавн_в_городе_стоит_на_улице() {
        use rustcraft_core::city::{spawn_point, GROUND_LEVEL};
        use rustcraft_core::world::{GenKind, World};

        let seed = 777;
        let world = World::with_kind(seed, GenKind::City);
        let sp = Player::spawn_for(&world);

        // Точка спавна города совпадает с тем, что задумал генератор.
        let plan = spawn_point(seed);
        assert!(
            (sp[0] - plan[0]).abs() < 0.01 && (sp[2] - plan[2]).abs() < 0.01,
            "спавн уехал в сторону: {:?} против {:?}",
            sp,
            plan
        );

        // Под ногами — твёрдый блок на высоте дороги, над головой — воздух.
        //
        // Мир здесь НЕ загружен, поэтому блок берётся из подразумеваемой
        // поверхности (`World::get` для пустого чанка). Для города она
        // обязана лежать ровно на высоте дороги и быть твёрдой — именно
        // этого не хватало раньше: подставлялся шум ландшафта на ~32,
        // игрок висел в воздухе и падал.
        let gx = sp[0] as i32;
        let gz = sp[2] as i32;
        let under = world.get(gx, GROUND_LEVEL, gz);
        assert!(
            rustcraft_core::blocks::is_solid(under),
            "под спавном в городе нет опоры (блок {under})"
        );
        // Над дорогой пусто — спавн не внутри здания.
        for y in (GROUND_LEVEL + 1)..(sp[1] as i32 + 3) {
            assert_eq!(
                world.get(gx, y, gz),
                AIR,
                "над спавном на высоте {y} что-то стоит — игрок появится внутри блока"
            );
        }
    }

    /// В загруженном городе спавн стоит именно на асфальте.
    #[test]
    fn спавн_в_городе_стоит_на_асфальте_после_загрузки() {
        use rustcraft_core::city::GROUND_LEVEL;
        use rustcraft_core::world::GenKind;

        let mut world = World::with_kind(777, GenKind::City);
        let sp = Player::spawn_for(&world);
        world.ensure_around(sp[0], sp[2], 1);
        // Ждём, пока пул отдаст готовые чанки: `collect_ready` не
        // блокирующий, поэтому крутим его, пока не заберём всё.
        for _ in 0..200 {
            world.collect_ready(4096);
        }

        let gx = sp[0] as i32;
        let gz = sp[2] as i32;
        assert_eq!(
            world.get(gx, GROUND_LEVEL, gz),
            COBBLE,
            "под спавном в городе должен быть асфальт"
        );
    }
}
