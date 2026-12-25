//! A pilot script is a bounded transaction over an immutable flight.
//! The compiler is the only producer of code. No host callbacks, addresses,
//! I/O or ambient clock are exposed to the evaluator.
mod compile;
mod sensors;
use super::{Priority, Wrench};
use crate::flight::{Flight, Hold};
use sensors::{Sensor, Snapshot};

pub const SOURCE_LIMIT: usize = 8192;
const CODE: usize = 384;
const LOCALS: usize = 16;
const DEPTH: usize = 24;
const NEST: usize = 4;
const REGISTERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Fault {
    Source,
    Syntax,
    Number,
    Name,
    Target,
    Size,
    Nesting,
    Statement,
    Block,
    Work,
    Queries,
    Visits,
    Writes,
    Math,
    Range,
    Unavailable,
    Changed,
}

impl Fault {
    pub fn message(self) -> &'static str {
        use Fault::*;
        match self {
            Source => "Use up to 8192 bytes of UTF-8",
            Syntax => "Check expression or punctuation",
            Number => "Expected a finite number",
            Name => "Unknown or misplaced name",
            Target => "Unknown control or register",
            Size => "Too many instructions or locals",
            Nesting => "Expression or block too deep",
            Statement => "Check command and arguments",
            Block => "Unmatched if, else or end",
            Work => "Instruction budget spent",
            Queries => "Sensor budget spent",
            Visits => "Part visit budget spent",
            Writes => "Output budget spent",
            Math => "Nonfinite calculation",
            Range => "Command outside its range",
            Unavailable => "Control unavailable",
            Changed => "Vehicle changed",
        }
    }
}

/// Lines start at one. Zero denotes a file or vehicle error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Error {
    pub line: u16,
    pub fault: Fault,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line != 0 {
            write!(f, "Line {} · ", self.line)?;
        }
        f.write_str(self.fault.message())
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Memory([f64; REGISTERS]);

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Work {
    pub units: u16,
    pub queries: u16,
    pub visits: u16,
    pub writes: u16,
}
impl Work {
    fn charge(&mut self, cost: u16) -> Result<(), Fault> {
        self.units += cost;
        if self.units > 1024 {
            return Err(Fault::Work);
        }
        Ok(())
    }
    fn query(&mut self, cost: u16) -> Result<(), Fault> {
        self.queries += 1;
        if self.queries > 160 {
            return Err(Fault::Queries);
        }
        self.charge(cost)
    }
    fn visit(&mut self) -> Result<(), Fault> {
        self.visits += 1;
        if self.visits > 96 {
            return Err(Fault::Visits);
        }
        self.charge(1)
    }
    fn write(&mut self) -> Result<(), Fault> {
        self.writes += 1;
        if self.writes > 16 {
            return Err(Fault::Writes);
        }
        Ok(())
    }
}

/// Default commands are neutral. Steering and throttle are normalized.
/// Explicit jet commands use newtons and newton-metres in vehicle axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Demand {
    pub throttle: f64,
    pub pitch: f64,
    pub yaw: f64,
    pub roll: f64,
    pub sas: Option<Hold>,
    pub priority: Priority,
    pub assist: bool,
    pub jets: Option<Wrench>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Fly(Demand),
    /// Seconds from activation. No command survives a sleep.
    Sleep(f64),
    Stop,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub action: Action,
    pub memory: Memory,
    pub work: Work,
}

#[derive(Clone, Copy, Debug)]
enum Target {
    Throttle,
    Pitch,
    Yaw,
    Roll,
    Fx,
    Fy,
    Fz,
    Tx,
    Ty,
    Tz,
    Memory(u8),
}
impl Target {
    fn store(self, v: f64, d: &mut Demand, m: &mut Memory) -> Result<(), Fault> {
        use Target::*;
        let bound = match self {
            Memory(i) => {
                m.0[i as usize] = v;
                return Ok(());
            }
            Throttle if v < 0. => return Err(Fault::Range),
            Throttle | Pitch | Yaw | Roll => 1.,
            _ => 1e12,
        };
        if v.abs() > bound {
            return Err(Fault::Range);
        }
        *match self {
            Throttle => &mut d.throttle,
            Pitch => &mut d.pitch,
            Yaw => &mut d.yaw,
            Roll => &mut d.roll,
            Fx => &mut d.jets.get_or_insert_default().force.x,
            Fy => &mut d.jets.get_or_insert_default().force.y,
            Fz => &mut d.jets.get_or_insert_default().force.z,
            Tx => &mut d.jets.get_or_insert_default().torque.x,
            Ty => &mut d.jets.get_or_insert_default().torque.y,
            Tz => &mut d.jets.get_or_insert_default().torque.z,
            Memory(_) => unreachable!(),
        } = v;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Unary {
    Neg,
    Abs,
    Sqrt,
    Sin,
    Cos,
    Not,
}
#[derive(Clone, Copy, Debug)]
enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    Atan2,
}
#[derive(Clone, Copy, Debug)]
enum Op {
    Const(f64),
    Read(Sensor),
    Recall(u8),
    Local(u8),
    Bind(u8),
    Unary(Unary),
    Binary(Binary),
    Clamp,
    Sum(u16),
    Next(u16),
    Unless(u16),
    Jump(u16),
    Set(Target),
    Sas(Option<Hold>),
    Priority(Priority),
    Assist,
    Wait,
    Stop,
}
#[derive(Clone, Copy, Debug)]
struct Instruction {
    op: Op,
    line: u16,
}

#[derive(Debug)]
pub struct Program {
    source: Box<str>,
    code: Box<[Instruction]>,
}

impl Program {
    /// Source accepted by this compiler, retained for a self-contained
    /// flight recording. No file lookup is needed to restore a program.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Compile once on the loading thread. The simulator sees only complete,
    /// immutable programs. The evaluator never allocates or parses text.
    pub fn compile(source: &str) -> Result<Self, Error> {
        compile::compile(source)
    }

    /// A rejected tick returns no commands or register updates. Registers
    /// read their old values throughout this tick, including after writes.
    pub fn evaluate(&self, flight: &Flight, elapsed: f64, memory: Memory) -> Result<Output, Error> {
        let mut line = 0;
        self.run(&Snapshot::new(flight, elapsed), memory, &mut line)
            .map_err(|fault| Error { line, fault })
    }

    fn run(&self, s: &Snapshot<'_>, memory: Memory, line: &mut u16) -> Result<Output, Fault> {
        if !s.elapsed.is_finite() || s.elapsed < 0. {
            return Err(Fault::Range);
        }
        let mut next = memory;
        let mut locals = [0.; LOCALS];
        let mut values = [0.; DEPTH];
        let mut slots = [0; NEST];
        let (mut sp, mut depth, mut pc) = (0, 0, 0);
        let mut work = Work::default();
        let mut d = Demand::default();
        let mut action = None;
        while pc < self.code.len() {
            let step = self.code[pc];
            *line = step.line;
            work.charge(1)?;
            pc += 1;
            match step.op {
                Op::Const(v) => {
                    values[sp] = v;
                    sp += 1;
                }
                Op::Recall(i) => {
                    values[sp] = memory.0[i as usize];
                    sp += 1;
                }
                Op::Local(i) => {
                    values[sp] = locals[i as usize];
                    sp += 1;
                }
                Op::Bind(i) => {
                    sp -= 1;
                    locals[i as usize] = values[sp];
                }
                Op::Read(sensor) => {
                    let slot = if depth > 0 { slots[depth - 1] } else { 0 };
                    values[sp] = s.read(sensor, slot, &mut work)?;
                    sp += 1;
                }
                Op::Unary(op) => {
                    let v = values[sp - 1];
                    use Unary::*;
                    values[sp - 1] = match op {
                        Neg => -v,
                        Abs => v.abs(),
                        Sqrt => v.sqrt(),
                        Sin => {
                            work.charge(6)?;
                            v.sin()
                        }
                        Cos => {
                            work.charge(6)?;
                            v.cos()
                        }
                        Not => f64::from(v == 0.),
                    };
                }
                Op::Binary(op) => {
                    sp -= 1;
                    let (a, b) = (values[sp - 1], values[sp]);
                    use Binary::*;
                    values[sp - 1] = match op {
                        Add => a + b,
                        Sub => a - b,
                        Mul => a * b,
                        Div => a / b,
                        Min => a.min(b),
                        Max => a.max(b),
                        Lt => f64::from(a < b),
                        Le => f64::from(a <= b),
                        Gt => f64::from(a > b),
                        Ge => f64::from(a >= b),
                        Eq => f64::from(a == b),
                        Ne => f64::from(a != b),
                        And => f64::from(a != 0. && b != 0.),
                        Or => f64::from(a != 0. || b != 0.),
                        Atan2 => {
                            work.charge(8)?;
                            a.atan2(b)
                        }
                    };
                }
                Op::Clamp => {
                    sp -= 2;
                    let (lo, hi) = (values[sp], values[sp + 1]);
                    if lo > hi {
                        return Err(Fault::Range);
                    }
                    values[sp - 1] = values[sp - 1].clamp(lo, hi);
                }
                Op::Sum(end) => {
                    values[sp] = 0.;
                    sp += 1;
                    if s.parts() == 0 {
                        pc = end.into();
                        continue;
                    }
                    work.visit()?;
                    slots[depth] = 0;
                    depth += 1;
                }
                Op::Next(start) => {
                    sp -= 1;
                    values[sp - 1] += values[sp];
                    slots[depth - 1] += 1;
                    if slots[depth - 1] < s.parts() {
                        work.visit()?;
                        pc = start.into();
                    } else {
                        depth -= 1;
                    }
                }
                Op::Unless(end) => {
                    sp -= 1;
                    if values[sp] == 0. {
                        pc = end.into();
                    }
                }
                Op::Jump(end) => {
                    pc = end.into();
                }
                Op::Set(target) => {
                    work.write()?;
                    sp -= 1;
                    target.store(values[sp], &mut d, &mut next)?;
                }
                Op::Sas(hold) => {
                    work.write()?;
                    d.sas = hold;
                }
                Op::Priority(p) => {
                    work.write()?;
                    d.priority = p;
                }
                Op::Assist => {
                    work.write()?;
                    d.assist = true;
                }
                Op::Wait => {
                    work.write()?;
                    sp -= 1;
                    let wake = values[sp];
                    if !(0. ..=1e9).contains(&wake) {
                        return Err(Fault::Range);
                    }
                    if wake > s.elapsed {
                        action = Some(Action::Sleep(wake));
                        break;
                    }
                }
                Op::Stop => {
                    work.write()?;
                    action = Some(Action::Stop);
                    break;
                }
            }
            if sp > 0 && !values[sp - 1].is_finite() {
                return Err(Fault::Math);
            }
        }
        debug_assert_eq!(sp, 0);
        Ok(Output {
            action: action.unwrap_or(Action::Fly(d)),
            memory: next,
            work,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    fn vernier() -> Flight {
        let mut f =
            Flight::try_new(&Craft::decode(include_str!("../../examples/vernier.craft")).unwrap())
                .unwrap();
        f.orbit_test();
        f
    }

    #[test]
    fn t06_program_uses_a_single_snapshot_and_commits_memory_once() {
        let f = vernier();
        let demo = Program::compile(include_str!("../../examples/vernier.pilot")).unwrap();
        for t in [0., 5., 6.5, 7., 9.] {
            let out = demo.evaluate(&f, t, Memory::default()).unwrap();
            match out.action {
                Action::Sleep(at) => assert!(t < 5. && at == 5.),
                Action::Fly(d) => {
                    assert!((5. ..9.).contains(&t));
                    assert_eq!(
                        d.jets.unwrap().force.x,
                        f.mass() * if t < 7. { 0.5 } else { -0.5 }
                    );
                }
                Action::Stop => assert_eq!(t, 9.),
            }
        }
        let script = Program::compile(
            "let n = sum(jet)
if n == 16 && abs(apoapsis - 1.8e5) < .001
    m0 = m0 + .25
    throttle = clamp(m0 * 2 - 0.1, 0, 1)
    m1 = sum(propellant)
    m2 = sum(slot * 2 + 1)
    m3 = cos(pi) + sqrt(4) * 3 / 2
    sas prograde
else
    stop
end",
        )
        .unwrap();
        let mut mem = Memory::default();
        for t in 0..4 {
            let out = script.evaluate(&f, t as f64, mem).unwrap();
            let Action::Fly(d) = out.action else { panic!() };
            assert_eq!(d.throttle, (mem.0[0] * 2. - 0.1).clamp(0., 1.));
            assert_eq!(d.sas, Some(Hold::Prograde));
            assert_eq!(out.work.visits, 57);
            mem = out.memory;
            assert_eq!(mem.0[0], (t + 1) as f64 * 0.25);
            assert!((mem.0[1] - f.stages().last().unwrap().fuel).abs() < 1e-8);
            assert_eq!(mem.0[2], 361.);
            assert_eq!(mem.0[3], 2.);
        }
    }

    #[test]
    fn t06_program_rejects_partial_writes_on_nested_queries_and_each_quota() {
        let f = vernier();
        let before = (f.mass(), f.throttle, f.time);
        for (expr, fault) in [
            ("sum(sum(1))", Fault::Visits),
            (
                "sum(mass+mass+mass+mass+mass+mass+mass+mass+mass)",
                Fault::Queries,
            ),
            ("sum(tilt+tilt+tilt+tilt+tilt+tilt)", Fault::Work),
            ("sqrt(-1)", Fault::Math),
            ("1/0", Fault::Math),
            ("1e300 * 1e300", Fault::Math),
            ("clamp(mass, 10, 0)", Fault::Range),
            ("2", Fault::Range),
        ] {
            let script = Program::compile(&format!("throttle = 1\nm0 = 1\nroll = {expr}")).unwrap();
            let error = script.evaluate(&f, 0., Memory::default()).unwrap_err();
            assert_eq!(error, Error { line: 3, fault }, "{expr}");
        }
        let script = Program::compile(&"sas damp\n".repeat(17)).unwrap();
        assert_eq!(
            script.evaluate(&f, 0., Memory::default()).unwrap_err(),
            Error {
                line: 17,
                fault: Fault::Writes
            }
        );
        assert_eq!((f.mass(), f.throttle, f.time), before);
        for source in [
            "",
            "else",
            "if 1",
            "tx = slot",
            "throttle = 1e309",
            "if 1\nelse\nelse\nend",
            "if 1\nlet a = 2\nend",
            "m8 = 1",
            "m1 = 1é",
            "let x = x+1",
            "fx = atan2(1)",
            "throttle = 1 extra",
            &"x".repeat(SOURCE_LIMIT + 1),
            &format!("roll = {}1", "-".repeat(DEPTH + 1)),
            &"stop\n".repeat(CODE + 1),
            "m0=sum(sum(sum(sum(sum(1)))))",
        ] {
            assert!(Program::compile(source).is_err(), "{source}");
        }
    }
}
