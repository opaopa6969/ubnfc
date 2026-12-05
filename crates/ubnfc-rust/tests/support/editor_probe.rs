use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        println!("{}", ubnfc_generated::editor::request(&line.unwrap()));
    }
}
