#[path = "../../crates/librarian-core/src/records/calendar.rs"]
mod calendar;
use std::io::BufRead;
fn main() {
    let mut passed = 0;
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut parts = line.split('\t');
        let expected = parts.next().unwrap() == "1";
        assert_eq!(calendar::distinct(parts), expected, "{line}");
        passed += 1;
    }
    println!("{} matched", passed);
}
