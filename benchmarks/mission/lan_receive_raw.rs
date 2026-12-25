mod after;
mod before;
mod thread_clock;
use std::{
    hint::black_box,
    io::Write,
    net::{TcpListener, TcpStream},
    time::Instant,
};
fn setup() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (b, _) = listener.accept().unwrap();
    b.set_nodelay(true).unwrap();
    (a, b)
}
macro_rules! run {
    ($module:ident, $name:ident $(, $buffer:ident)?) => {{
        let (a, mut b) = setup();
        let mut l = $module::Link::new(a).unwrap();
        let now = Instant::now();
        $(let mut $buffer = Box::new([0; 65536]);)?
        let mut frame = Vec::new();
        let data = vec![123u8; $name];
        if $name != 0 { $module::frame(&mut frame, &data); }
        let reps = if $name > 4096 { 1000 } else { 20000 };
        let mut samples = Vec::new();
        for batch in 0..8 {
            let mut elapsed = 0;
            for _ in 0..reps {
                if $name != 0 { b.write_all(&frame).unwrap(); }
                let t = thread_clock::thread_ns();
                l.receive(now $(, &mut $buffer)?).unwrap();
                let mut result = l.next().unwrap();
                if $name != 0 {
                    while result.is_none() {
                        l.receive(now $(, &mut $buffer)?).unwrap();
                        result = l.next().unwrap();
                    }
                }
                elapsed += thread_clock::thread_ns() - t;
                assert_eq!(result, if $name == 0 { None } else { Some(&data[..]) });
                black_box(result);
            }
            if batch > 0 { samples.push(elapsed / reps); }
        }
        samples.sort_unstable();
        (samples[3], samples[6])
    }}
}
fn main() {
    for pair in 0..5 {
        for n in [0, 22, 256, 16384, 65500] {
            let (a, b) = if pair % 2 == 0 {
                (run!(before, n), run!(after, n, scratch))
            } else {
                let b = run!(after, n, scratch);
                let a = run!(before, n);
                (a, b)
            };
            println!("{pair} {n} {} {} {} {}", a.0, a.1, b.0, b.1);
        }
    }
}
