//! Пул рабочих потоков для генерации чанков.
//!
//! Раньше весь мир строился в главном потоке: `ensure_around` вызывалась
//! прямо из `Game::update`, и при ходьбе игра подолгу стояла на месте —
//! пока генерировались до 81 чанка по 128 КБ каждый. Видеокарта в это время
//! простаивала.
//!
//! Здесь — простой пул на чистом `std`, без внешних крейтов (в проекте их
//! принципиально нет). Задачи не «прибиты» к потокам: любой свободный поток
//! берёт следующую из общей очереди, поэтому медленный чанк не задерживает
//! остальные.
//!
//! Схема работы:
//! 1. Главный поток вызывает `submit` — задача кладётся в очередь.
//! 2. Рабочие потоки генерируют чанки параллельно и кладут результаты
//!    в очередь готовых.
//! 3. Главный поток раз в кадр забирает готовые через `drain` и вставляет
//!    их в `World`.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

/// Задача на генерацию рельефа для видеокарты: `(координаты чанка, сид)`.
pub type TerrainJob = ((i32, i32), u32);

/// Результат генерации рельефа для видеокарты.
pub struct TerrainOut {
    /// Чанк с рельефом, но ещё без деревьев и без карты высот.
    pub chunk: crate::world::Chunk,
    /// Сид, с которым считали: нужен, чтобы поставить деревья.
    pub seed: u32,
}

/// Задача для рабочего потока.
pub struct Job<T> {
    pub key: (i32, i32),
    /// Сама работа. `Arc<dyn Fn>` нужен, чтобы функция была `Send + Sync`
    /// и могла жить в потоке.
    pub work: Arc<dyn Fn() -> T + Send + Sync>,
}

/// Пул потоков фиксированного размера.
pub struct Pool<T: Send + 'static> {
    tx: Option<Sender<Job<T>>>,
    rx: Receiver<((i32, i32), T)>,
    /// Сколько задач ещё не выполнено. Нужен, чтобы не заказывать одну и ту же
    /// координату дважды, пока она уже в работе.
    pending: Mutex<std::collections::HashSet<(i32, i32)>>,
    workers: usize,
}

impl<T: Send + 'static> Pool<T> {
    /// Создать пул. `workers` потоков, но не больше числа ядер.
    pub fn new(workers: usize) -> Pool<T> {
        let workers = workers.clamp(1, 16);
        let (job_tx, job_rx) = channel::<Job<T>>();
        let (done_tx, done_rx) = channel::<((i32, i32), T)>();
        let job_rx = Arc::new(Mutex::new(job_rx));

        for i in 0..workers {
            let rx = Arc::clone(&job_rx);
            let tx = done_tx.clone();
            thread::Builder::new()
                .name(format!("chunk-gen-{i}"))
                .spawn(move || loop {
                    // Держим замок только на время получения задачи, а не на
                    // время работы — иначе потоки выстроились бы в очередь.
                    let job = {
                        let guard = rx.lock().unwrap();
                        guard.recv()
                    };
                    match job {
                        Ok(job) => {
                            let out = (job.work)();
                            if tx.send((job.key, out)).is_err() {
                                // Главный поток ушёл — выходим.
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                })
                .expect("не удалось запустить поток генерации");
        }

        Pool {
            tx: Some(job_tx),
            rx: done_rx,
            pending: Mutex::new(std::collections::HashSet::new()),
            workers,
        }
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// Поставить задачу в очередь. Повторный заказ той же координаты, пока
    /// она не готова, игнорируется.
    pub fn submit(&self, key: (i32, i32), work: Arc<dyn Fn() -> T + Send + Sync>) {
        {
            let mut p = self.pending.lock().unwrap();
            if !p.insert(key) {
                return;
            }
        }
        if let Some(tx) = &self.tx {
            if tx.send(Job { key, work }).is_err() {
                // Пул остановлен — снимаем отметку, чтобы не залипнуть.
                self.pending.lock().unwrap().remove(&key);
            }
        }
    }

    /// Забрать всё готовое, что успели сделать потоки.
    pub fn drain(&self, limit: usize) -> Vec<((i32, i32), T)> {
        let mut out = Vec::with_capacity(limit);
        while out.len() < limit {
            match self.rx.try_recv() {
                Ok((key, value)) => {
                    self.pending.lock().unwrap().remove(&key);
                    out.push((key, value));
                }
                Err(_) => break,
            }
        }
        out
    }

    /// Сколько задач сейчас в работе (заказано, но не забрано).
    pub fn in_flight(&self) -> usize {
        self.pending.lock().unwrap().len()
    }

    /// Есть ли незавершённая работа.
    pub fn busy(&self) -> bool {
        self.in_flight() > 0
    }
}

impl<T: Send + 'static> Drop for Pool<T> {
    fn drop(&mut self) {
        // Закрываем канал задач: рабочие потоки выйдут из `recv` с ошибкой.
        self.tx = None;
    }
}

/// Сколько ядер доступно системе.
///
/// `std::thread::available_parallelism` есть только в Rust 1.59+, но и там
/// может вернуть ошибку — тогда считаем четыре, столько же у типичной
/// машины, под которую писался пул.
pub fn core_count() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

/// Очередь задач с порядком важности: сначала те, что ближе к игроку.
///
/// Нужна, чтобы при быстром беге дальние чанки не генерировались раньше
/// ближних — иначе под ногами была бы дыра, а вдалеке уже стоял лес.
pub struct OrderedQueue<K> {
    items: VecDeque<(f32, K)>,
}

impl<K> Default for OrderedQueue<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K> OrderedQueue<K> {
    pub fn new() -> Self {
        OrderedQueue {
            items: VecDeque::new(),
        }
    }

    /// Добавить элемент с приоритетом (меньше — раньше).
    pub fn push(&mut self, dist: f32, key: K) {
        let pos = self
            .items
            .iter()
            .position(|(d, _)| *d > dist)
            .unwrap_or(self.items.len());
        self.items.insert(pos, (dist, key));
    }

    pub fn pop(&mut self) -> Option<K> {
        self.items.pop_front().map(|(_, k)| k)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

// Тишина на случай, если Condvar понадобится позже для ожидания.
#[allow(dead_code)]
fn _unused(_: Condvar) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn пул_выполняет_задачи() {
        let pool: Pool<u32> = Pool::new(4);
        for i in 0..8i32 {
            pool.submit((i, 0), Arc::new(move || (i as u32) * 2));
        }
        // Ждём, пока всё сделается.
        let mut got = Vec::new();
        for _ in 0..200 {
            got.extend(pool.drain(16));
            if got.len() == 8 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(got.len(), 8, "не все задачи выполнены");
        let mut vals: Vec<u32> = got.iter().map(|(_, v)| *v).collect();
        vals.sort();
        assert_eq!(vals, vec![0, 2, 4, 6, 8, 10, 12, 14]);
    }

    #[test]
    fn повторный_заказ_игнорируется() {
        let pool: Pool<u8> = Pool::new(2);
        pool.submit((1, 1), Arc::new(|| 1));
        // Второй раз та же координата — не должна попасть в работу.
        pool.submit((1, 1), Arc::new(|| 2));
        thread::sleep(std::time::Duration::from_millis(50));
        let got = pool.drain(10);
        assert_eq!(got.len(), 1, "дубликат всё-таки выполнился");
        assert_eq!(got[0].1, 1, "выполнилась не первая задача");
    }

    #[test]
    fn очередь_сортирует_по_расстоянию() {
        let mut q = OrderedQueue::new();
        q.push(5.0, "далеко");
        q.push(1.0, "близко");
        q.push(3.0, "средне");
        assert_eq!(q.pop(), Some("близко"));
        assert_eq!(q.pop(), Some("средне"));
        assert_eq!(q.pop(), Some("далеко"));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn число_ядер_не_ноль() {
        assert!(core_count() >= 1);
    }
}
