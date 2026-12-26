use std::{env, fs, process::exit};
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let dir = env::current_exe().unwrap().parent().unwrap().to_owned();
    let is = |a: &str, b: &str| args.len() > 1 && args[0] == a && args[1] == b;
    if is("pr", "list") {
        print!("{}", fs::read_to_string(dir.join("prs.json")).unwrap());
    } else if is("pr", "view") {
        if args.join(" ").contains("headRefOid,mergedAt") {
            print!("{}", fs::read_to_string(dir.join(format!("pr-{}.json", args[2]))).unwrap());
        } else {
            eprintln!("no pull requests found");
            exit(1);
        }
    } else {
        eprintln!("offline");
        exit(1);
    }
}
