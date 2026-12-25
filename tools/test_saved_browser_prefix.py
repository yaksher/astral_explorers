#!/usr/bin/env python3
"""Source-linked neutral saved-name browser prefix and reopen checks.
Extract actual List/type_prefix, Scroll and read-only Library name listing.
No desktop Cargo build, craft decoding, simulation, or native UI timing.
"""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

BASE = "4e660edcfc1531e5226d099940eec57502ec855e"
ROOT = Path(__file__).resolve().parents[1]


def between(source, start, end):
    i = source.index(start)
    return source[i:source.index(end, i)]


def library(source):
    return ("use std::{io,path::{Path,PathBuf}};\n"
            + between(source, "pub(super) const MAX_NAME_CHARS", "#[derive(Debug, PartialEq, Eq)]")
            + "pub(super) struct Library(Option<PathBuf>);\nimpl Library {\n"
            + between(source, "    #[cfg(test)]\n    pub(super) fn at(", "    fn folder(")
            + between(source, "    fn folder(", "    fn path(")
            + between(source, "    pub(super) fn names(", "    pub(super) fn load(") + "}\n"
            + (between(source, "fn sort_names(", "// Create the new directory entry atomically") if "fn sort_names(" in source else ""))


def module(design, catalog, files):
    scroll = between(catalog, "#[derive(Default)]\npub(crate) struct Scroll", "impl Scroll {")
    scroll += "impl Scroll {\n" + between(catalog, "    pub(crate) fn first_row(", "    pub(super) fn move_rows(") + "}\n"
    return ("mod files {\n" + library(files) + "}\nmod catalogue {\n" + scroll + "}\n"
            + "pub(super) " + between(design, "struct List {", "impl Editor {")
            + between(design, "impl List {", "    fn draw(") + "}\n")


# Only the diagnostic calls these wrappers. Both timed paths construct the
# same neutral List and run the exact type_prefix() and actual scroll methods.
WRAPPERS = """impl List {
    pub(super) fn setup(names:Vec<String>)->Self{Self{names,prefix:String::new(),scroll:catalogue::Scroll::default(),selected:0,error:None}}
    pub(super) fn edit(&mut self, bytes:&[u8]) -> (usize,usize,Option<&'static str>,bool) {self.type_prefix(bytes);(self.selected,self.scroll.first_row(self.names.len(),ROWS),self.error,self.names.get(self.selected).is_some_and(|n|self.matches(n)))}
    pub(super) fn clear(&mut self){self.prefix.clear();self.selected=0;self.scroll=catalogue::Scroll::default();self.error=Some("test error");}
}
"""


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--candidate",help="exact candidate commit instead of working tree")
    parser.add_argument("--tests-only", action="store_true")
    parser.add_argument("--cpu", help="Linux taskset affinity for timed probe")
    args=parser.parse_args()
    def read(ref,path):
        return subprocess.check_output(["git","show",f"{ref}:{path}"],cwd=ROOT,text=True) if ref else (ROOT/path).read_text()
    def source(ref):
        return module(read(ref,"src/editor/designs.rs"), read(ref,"src/editor/catalogue.rs"),read(ref,"src/editor/files.rs"))
    with tempfile.TemporaryDirectory() as tmp:
        p=Path(tmp)
        candidate=source(args.candidate)
        if args.tests_only:
            (p/"main.rs").write_text("mod candidate {\n"+candidate+"\n#[cfg(test)] mod tests {\n"+read(args.candidate,"src/editor/designs_prefix_tests.rs")+"\n}}\n")
            subprocess.run(["rustc","--edition","2024","--test","-C","opt-level=1","-A","dead_code","main.rs","-o","probe"],cwd=p,check=True)
            subprocess.run([str(p/"probe"),"--test-threads=1"],check=True)
            return
        (p/"before.rs").write_text(source(BASE)+WRAPPERS)
        (p/"after.rs").write_text(candidate+WRAPPERS)
        shutil.copy(ROOT/"benchmarks/mission/browser_prefix_probe.rs",p/"main.rs")
        shutil.copy(ROOT/"examples/common/thread_clock.rs",p/"thread_clock.rs")
        subprocess.run(["rustc","--edition","2024","-O","-A","dead_code","main.rs","-o","probe"],cwd=p,check=True)
        subprocess.run((["taskset","-c",args.cpu] if args.cpu else [])+[str(p/"probe")],check=True)

if __name__=="__main__":main()
