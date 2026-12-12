#![no_std]
#![no_main]

use user::{eprint, print};

const WIDTH: i32 = 40;
const HEIGHT: i32 = 16;
const MAX_SNAKE: usize = 256;

user::entry!(main);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

struct Game {
    snake: [u16; MAX_SNAKE],
    len: usize,
    dir: Dir,
    food: u16,
    score: u32,
    rng: u64,
    alive: bool,
    started: bool,
}

impl Game {
    fn new() -> Self {
        let seed = user::time().unwrap_or(1) ^ 0x9E37_79B9_7F4A_7C15;
        let mut game = Self {
            snake: [0; MAX_SNAKE],
            len: 4,
            dir: Dir::Right,
            food: 0,
            score: 0,
            rng: if seed == 0 { 1 } else { seed },
            alive: true,
            started: false,
        };
        for index in 0..game.len {
            game.snake[index] = (HEIGHT as u16 / 2) * WIDTH as u16 + (3 - index as u16);
        }
        game.food = game.pick_food();
        game
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng ^ user::time().unwrap_or(0);
        if x == 0 {
            x = 0x517c_c1b7_2722_0a95;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 32) as u32 ^ (x as u32)
    }

    fn set_dir(&mut self, prev: Dir, dir: Dir) -> bool {
        let opposite = matches!(
            (prev, dir),
            (Dir::Up, Dir::Down)
                | (Dir::Down, Dir::Up)
                | (Dir::Left, Dir::Right)
                | (Dir::Right, Dir::Left)
        );
        if !opposite && dir != self.dir {
            self.dir = dir;
            true
        } else {
            false
        }
    }

    fn pick_food(&mut self) -> u16 {
        let occupied = self.len as u32;
        let free = (WIDTH * HEIGHT) as u32 - occupied;
        let mut target = self.next_rand() % free.max(1);
        for cell in 0..(WIDTH * HEIGHT) as u16 {
            if self.snake[..self.len].contains(&cell) {
                continue;
            }
            if target == 0 {
                return cell;
            }
            target -= 1;
        }
        0
    }

    fn step(&mut self) {
        if !self.alive {
            return;
        }
        let head = self.snake[0];
        let x = (head as i32) % WIDTH;
        let y = (head as i32) / WIDTH;
        let (dx, dy) = match self.dir {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        };
        let nx = x + dx;
        let ny = y + dy;
        if !(0..WIDTH).contains(&nx) || !(0..HEIGHT).contains(&ny) {
            self.alive = false;
            return;
        }
        let next = (ny * WIDTH + nx) as u16;
        let grow = next == self.food;
        let body = if grow { self.len } else { self.len - 1 };
        if self.snake[..body].contains(&next) {
            self.alive = false;
            return;
        }

        if grow && self.len < MAX_SNAKE {
            self.len += 1;
        }
        for index in (1..self.len).rev() {
            self.snake[index] = self.snake[index - 1];
        }
        self.snake[0] = next;

        if grow {
            self.score += 1;
            self.food = self.pick_food();
        }
    }

    fn render(&self) {
        let mut out = [0u8; 1200];
        let mut len = 0usize;
        let mut push = |byte: u8| {
            if len < out.len() {
                out[len] = byte;
                len += 1;
            }
        };

        for byte in b"\x1b[2J\x1b[Hular: skor " {
            push(*byte);
        }
        let mut digits = [0u8; 10];
        let mut count = 0usize;
        let mut val = self.score;
        if val == 0 {
            push(b'0');
        } else {
            while val > 0 {
                digits[count] = b'0' + (val % 10) as u8;
                val /= 10;
                count += 1;
            }
            for i in (0..count).rev() {
                push(digits[i]);
            }
        }
        for byte in b"  (WASD/panah, q keluar)\n" {
            push(*byte);
        }
        if !self.started {
            for byte in b"Tekan WASD/panah untuk mulai\n" {
                push(*byte);
            }
        }
        push(b'+');
        for _ in 0..WIDTH {
            push(b'-');
        }
        push(b'+');
        push(b'\n');

        for y in 0..HEIGHT {
            push(b'|');
            for x in 0..WIDTH {
                let cell = (y * WIDTH + x) as u16;
                let glyph = if cell == self.snake[0] {
                    b'O'
                } else if self.snake[..self.len].contains(&cell) {
                    b'o'
                } else if cell == self.food {
                    b'*'
                } else {
                    b' '
                };
                push(glyph);
            }
            push(b'|');
            push(b'\n');
        }

        push(b'+');
        for _ in 0..WIDTH {
            push(b'-');
        }
        push(b'+');
        push(b'\n');
        let _ = user::write(user::FD_STDOUT, &out[..len]);
    }
}

fn main() -> u64 {
    let mut game = Game::new();
    game.render();

    let mut quit = false;
    while !quit {
        let prev_dir = game.dir;
        let mut turned = false;
        while user::poll(user::FD_STDIN).unwrap_or(0) == 1 {
            let mut byte = [0u8; 1];
            if user::read(user::FD_STDIN, &mut byte).unwrap_or(0) == 0 {
                break;
            }

            let wanted = match byte[0] {
                b'q' | b'Q' => {
                    quit = true;
                    None
                }
                b'w' | b'W' | user::KEY_UP => Some(Dir::Up),
                b's' | b'S' | user::KEY_DOWN => Some(Dir::Down),
                b'a' | b'A' | user::KEY_LEFT => Some(Dir::Left),
                b'd' | b'D' | user::KEY_RIGHT => Some(Dir::Right),
                _ => None,
            };
            if let Some(dir) = wanted {
                if !turned {
                    turned = game.set_dir(prev_dir, dir);
                }
                game.started = true;
            }
        }
        if quit {
            break;
        }
        if !game.started {
            let _ = user::sleep(50);
            continue;
        }

        game.step();
        game.render();
        if !game.alive {
            break;
        }
        let _ = user::sleep(150);
    }

    if !game.alive {
        print!("\x1b[2J\x1b[H");
        print!(
            "Game over! skor {}. Tekan tombol apa saja untuk keluar.\n",
            game.score
        );
        let mut byte = [0u8; 1];
        let _ = user::read(user::FD_STDIN, &mut byte);
    } else {
        eprint!("snake: keluar, skor {}\n", game.score);
    }
    0
}
