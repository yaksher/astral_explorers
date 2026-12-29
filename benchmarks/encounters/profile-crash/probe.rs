#[inline(never)]
#[unsafe(no_mangle)]
pub fn choose(x: usize) -> usize {
    if x & 1023 == 0 { x / 3 } else { x + 5 }
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    println!("{}", (0..n).map(choose).sum::<usize>());
}
