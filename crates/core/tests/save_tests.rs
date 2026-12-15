//! Тесты сохранения: мир, игрок, время суток и содержимое сумки должны
//! переживать запись в файл и обратное чтение без потерь.

#[cfg(test)]
mod tests {
    use rustcraft_core::blocks::{AIR, COBBLE, STONE};
    use rustcraft_core::inventory::Inventory;
    use rustcraft_core::player::Player;
    use rustcraft_core::save::{self, Extras};
    use rustcraft_core::world::World;

    /// Время суток и сумка раньше не сохранялись вовсе: после перезапуска
    /// игра начиналась с утра, а собранные предметы исчезали.
    #[test]
    fn время_и_сумка_переживают_запись() {
        let mut w = World::new(4242);
        let (sx, sz) = (w.spawn[0], w.spawn[2]);
        w.ensure_around(sx, sz, 2);
        let p = Player::new([sx as f32 + 0.5, 80.0, sz as f32 + 0.5]);

        let mut hot = Inventory::default_hotbar();
        let mut bag = Inventory::new(36);
        bag.add(COBBLE, 17);
        bag.add(STONE, 5);
        // Хотбар правим так, чтобы отличие от значения по умолчанию было видно.
        hot.set(0, rustcraft_core::inventory::Slot::new(STONE, 9));

        let data = save::save(
            &w,
            &p,
            &Extras {
                time: 1234.5,
                hotbar: &hot.snapshot(),
                bag: &bag.snapshot(),
                stash: None,
            },
        );

        let got = save::load(&data, 1);
        assert!(got.ok, "файл должен читаться");
        assert!((got.time - 1234.5).abs() < 0.01, "время суток потерялось");
        assert_eq!(got.bag.len(), 36, "сумка должна сохранить размер сетки");
        assert_eq!(got.bag[0], (COBBLE, 17));
        assert_eq!(got.bag[1], (STONE, 5));
        assert_eq!(got.bag[2], (AIR, 0), "пустая ячейка осталась пустой");
        assert_eq!(got.hotbar[0], (STONE, 9), "хотбар восстановлен по местам");
    }

    /// Правки блоков по-прежнему доезжают до файла: проверяем, что переход
    /// на новую версию формата не сломал основное — сам мир.
    #[test]
    fn правки_блоков_сохраняются() {
        let mut w = World::new(99);
        let (sx, sz) = (w.spawn[0], w.spawn[2]);
        w.ensure_around(sx, sz, 1);
        let top = w.column_top(sx as i32, sz as i32);
        assert!(
            w.set(sx as i32, top + 1, sz as i32, COBBLE),
            "поставить блок над землёй"
        );

        let p = Player::new([sx as f32, top as f32 + 3.0, sz as f32]);
        let hot = Inventory::default_hotbar();
        let bag = Inventory::new(36);
        let data = save::save(
            &w,
            &p,
            &Extras {
                time: 0.0,
                hotbar: &hot.snapshot(),
                bag: &bag.snapshot(),
                stash: None,
            },
        );

        let mut got = save::load(&data, 1);
        got.world.ensure_around(sx, sz, 1);
        assert_eq!(
            got.world.get(sx as i32, top + 1, sz as i32),
            COBBLE,
            "правка блока потерялась"
        );
    }

    /// Битые данные не должны падать: игра начинается с нового мира.
    #[test]
    fn битый_файл_не_падает() {
        let got = save::load(b"garbage", 7);
        assert!(!got.ok);
        assert!(got.bag.is_empty());
    }

    /// Второе измерение (запасной мир) переживает запись и чтение: у него
    /// свой вид генерации, своя позиция и время суток.
    #[test]
    fn второе_измерение_сохраняется() {
        use rustcraft_core::save::StashExtra;
        use rustcraft_core::world::GenKind;

        let mut w = World::new(4242);
        let mut g = World::with_kind(4242, GenKind::City);
        let (sx, sz) = (w.spawn[0], w.spawn[2]);
        w.ensure_around(sx, sz, 1);
        let (cx, cz) = (g.spawn[0], g.spawn[2]);
        g.ensure_around(cx, cz, 1);
        let p = Player::new([sx as f32, 80.0, sz as f32]);
        let hot = Inventory::default_hotbar();
        let bag = Inventory::new(36);
        let data = save::save(
            &w,
            &p,
            &Extras {
                time: 0.5,
                hotbar: &hot.snapshot(),
                bag: &bag.snapshot(),
                stash: Some(&StashExtra {
                    world: &g,
                    pos: [cx, 70.0, cz],
                    yaw: 1.2,
                    pitch: -0.3,
                    time: 0.9,
                    hotbar: &[],
                    bag: &[],
                }),
            },
        );
        let got = save::load(&data, 1);
        assert!(got.ok);
        let st = got.stash.expect("второе измерение должно сохраниться");
        assert_eq!(st.world.gen, GenKind::City);
        assert!((st.time - 0.9).abs() < 0.01);
        assert_eq!(st.pos[0], cx);
        assert_eq!(st.pos[1], 70.0);
        assert_eq!(st.pos[2], cz);
        assert!((st.yaw - 1.2).abs() < 0.001);
    }

    /// Снятие формулы обязано вернуть обычный рельеф.
    ///
    /// Раньше убирался только сам `formula`, а уже построенные чанки
    /// оставались в виде, который нарисовало выражение: «снять формулу»
    /// ничего не меняло, пока чанк не выгрузится и не вернётся.
    #[test]
    fn снятие_формулы_возвращает_рельеф() {
        use rustcraft_core::formula::{self, Mode};

        let mut w = World::new(555);
        let (sx, sz) = (w.spawn[0], w.spawn[2]);
        w.ensure_around(sx, sz, 1);
        let (x, z) = (sx as i32, sz as i32);
        let plain = w.column_top(x, z);

        // Ставим ровную плиту на высоте 60 — так обычный рельеф точно не
        // выглядит, и подмену видно без оговорок.
        let expr = formula::parse("60").expect("разбор");
        w.formula = Some((expr.clone(), Mode::Height));
        formula::rebuild_all(&mut w, &expr, Mode::Height, 0.0);
        assert_eq!(w.column_top(x, z), 60, "формула должна дать плиту");

        // Снимаем формулу — как это делает пустая строка в консоли.
        w.formula = None;
        let n = w.rebuild_plain_all();
        assert!(n > 0, "должен перестроиться хотя бы один чанк");
        assert_eq!(
            w.column_top(x, z),
            plain,
            "после снятия формулы рельеф обязан стать прежним"
        );
    }
}
