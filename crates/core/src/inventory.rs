//! Инвентарь: сетка ячеек с блоками и счётчиком.
//!
//! Зачем отдельный модуль, а не массив в `Game`: логика «положить/взять»
//! одинакова для хотбара, сундуков и экрана инвентаря. Если размазать её
//! по интерфейсу, при первом же изменении правил (например, «стак не
//! больше 64») придётся править пять мест и где-то забыть.
//!
//! Стек — это пара «блок + количество». Пустая ячейка — `count == 0`,
//! поле `block` при этом всё равно хранит что-то осмысленное (обычно
//! последний блок), чтобы интерфейсу не приходилось проверять `Option`.

use crate::blocks::{self, BlockId};

/// Максимум блоков в одной ячейке.
pub const STACK_MAX: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub block: BlockId,
    pub count: i32,
}

impl Slot {
    pub const EMPTY: Slot = Slot {
        block: blocks::AIR,
        count: 0,
    };

    pub fn new(block: BlockId, count: i32) -> Slot {
        if count <= 0 {
            return Slot { block, count: 0 };
        }
        // ВНИМАНИЕ: превышение над `STACK_MAX` не обрезаем молча.
        // Обрезка прячет ошибку вызова: `add` посчитает, что положил всё,
        // а на деле часть блоков исчезнет. `add` сам следит за пределом.
        Slot { block, count }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count <= 0
    }
}

/// Сетка ячеек фиксированного размера.
///
/// Размер задаётся при создании: хотбар — 12, инвентарь — 36.
#[derive(Clone)]
pub struct Inventory {
    slots: Vec<Slot>,
}

impl Inventory {
    pub fn new(size: usize) -> Inventory {
        Inventory {
            slots: vec![Slot::EMPTY; size],
        }
    }

    /// Хотбар по умолчанию: по стаку каждого блока из набора.
    pub fn default_hotbar() -> Inventory {
        let mut inv = Inventory::new(blocks::HOTBAR.len());
        for (i, b) in blocks::HOTBAR.iter().enumerate() {
            inv.slots[i] = Slot::new(*b, STACK_MAX);
        }
        inv
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_empty())
    }

    #[inline]
    pub fn get(&self, i: usize) -> Slot {
        self.slots.get(i).copied().unwrap_or(Slot::EMPTY)
    }

    /// Слепок для сохранения: (блок, количество) по ячейкам подряд.
    ///
    /// Пустые ячейки пишутся как (0, 0) — так сохраняется их положение,
    /// иначе после загрузки предметы съехали бы к началу сетки.
    pub fn snapshot(&self) -> Vec<(u8, u32)> {
        self.slots
            .iter()
            .map(|s| {
                if s.count > 0 {
                    (s.block, s.count as u32)
                } else {
                    (0u8, 0u32)
                }
            })
            .collect()
    }

    /// Восстановить сетку из слепка. Лишние ячейки отбрасываются, недостающие
    /// остаются пустыми — файл мог быть записан другой версией игры.
    pub fn restore(&mut self, from: &[(u8, u32)]) {
        for (i, &(block, count)) in from.iter().enumerate() {
            if i >= self.slots.len() {
                break;
            }
            self.slots[i] = if count == 0 {
                Slot::EMPTY
            } else {
                Slot::new(block, count.min(i32::MAX as u32) as i32)
            };
        }
    }

    #[inline]
    pub fn set(&mut self, i: usize, slot: Slot) {
        if let Some(s) = self.slots.get_mut(i) {
            *s = slot;
        }
    }

    /// Положить блоки. Возвращает остаток, который не влез.
    ///
    /// Сначала досыпаем в ячейки с тем же блоком (не переполняя стек),
    /// потом занимаем пустые. Такой порядок важен: иначе инвентарь
    /// забивается недобитыми стеками по одному блоку.
    pub fn add(&mut self, block: BlockId, mut count: i32) -> i32 {
        if count <= 0 || block == blocks::AIR {
            return count.max(0);
        }
        for s in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if s.block == block && s.count > 0 && s.count < STACK_MAX {
                let take = (STACK_MAX - s.count).min(count);
                s.count += take;
                count -= take;
            }
        }
        for s in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if s.is_empty() {
                let take = STACK_MAX.min(count);
                *s = Slot::new(block, take);
                count -= take;
            }
        }
        count
    }

    /// Взять до `count` блоков из ячейки. Возвращает, сколько взяли.
    pub fn take(&mut self, i: usize, count: i32) -> i32 {
        let Some(s) = self.slots.get_mut(i) else {
            return 0;
        };
        if s.is_empty() || count <= 0 {
            return 0;
        }
        let taken = s.count.min(count);
        s.count -= taken;
        if s.count == 0 {
            // Ячейка пуста, но блок запоминаем: так интерфейс показывает
            // «что здесь лежало» и повторная вставка того же блока идёт
            // в привычное место.
            s.count = 0;
        }
        taken
    }

    /// Сколько всего блоков такого типа.
    pub fn count_of(&self, block: BlockId) -> i32 {
        self.slots
            .iter()
            .filter(|s| s.block == block)
            .map(|s| s.count.max(0))
            .sum()
    }

    /// Убрать один блок из ячейки. Возвращает `true`, если что-то убрали.
    pub fn remove_one(&mut self, i: usize) -> bool {
        self.take(i, 1) == 1
    }

    /// Найти первую ячейку с блоком.
    pub fn find(&self, block: BlockId) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.block == block && !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_fills_partial_stacks_first() {
        let mut inv = Inventory::new(2);
        inv.set(0, Slot::new(blocks::STONE, 60));
        // В ячейке 60, предел 64 — влезет только 4, остаток 6 должен
        // уйти в пустую ячейку.
        let rest = inv.add(blocks::STONE, 10);
        assert_eq!(rest, 0, "все 10 блоков должны поместиться");
        assert_eq!(inv.get(0).count, STACK_MAX, "первый стек досыпан до предела");
        assert_eq!(inv.get(1).count, 6, "остаток лёг в свободную ячейку");
        assert_eq!(inv.count_of(blocks::STONE), 70);
    }

    #[test]
    fn add_reports_overflow() {
        // Ячейки забиты до предела — возвращаем остаток, а не теряем блоки.
        let mut inv = Inventory::new(1);
        inv.set(0, Slot::new(blocks::DIRT, STACK_MAX));
        assert_eq!(inv.add(blocks::DIRT, 5), 5);
    }

    #[test]
    fn take_empties_slot_but_keeps_block() {
        let mut inv = Inventory::new(1);
        inv.set(0, Slot::new(blocks::DIRT, 3));
        assert_eq!(inv.take(0, 5), 3);
        assert!(inv.get(0).is_empty());
        assert_eq!(inv.get(0).block, blocks::DIRT);
    }

    #[test]
    fn default_hotbar_is_full() {
        let inv = Inventory::default_hotbar();
        assert_eq!(inv.len(), blocks::HOTBAR.len());
        for i in 0..inv.len() {
            assert_eq!(inv.get(i).count, STACK_MAX);
        }
    }
}
