fn main() {
    println!("{}", (0..16384).map(probe::choose).sum::<usize>());
}
