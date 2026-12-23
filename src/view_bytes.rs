//! Little-endian view values for a flight checkpoint. No platform objects,
//! pointer gestures, caches or worker handles belong to the restored view.
use astral_explorers::flight::{Body, Vec3};

#[derive(Default)]
pub(crate) struct Output(pub Vec<u8>);

impl Output {
    pub fn byte(&mut self, value: u8) {
        self.0.push(value)
    }
    pub fn count(&mut self, value: usize) {
        self.0.extend((value as u32).to_le_bytes());
    }
    pub fn number(&mut self, value: f64) {
        self.0.extend(value.to_le_bytes())
    }
    pub fn vector(&mut self, v: Vec3) {
        for n in [v.x, v.y, v.z] {
            self.number(n);
        }
    }
    pub fn body(&mut self, body: Body) {
        self.byte(body as u8)
    }
    pub fn optional<T>(&mut self, value: Option<T>, write: impl FnOnce(&mut Self, T)) {
        self.byte(u8::from(value.is_some()));
        if let Some(v) = value {
            write(self, v);
        }
    }
}

pub(crate) struct Input<'a>(pub &'a [u8]);
impl Input<'_> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (v, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*v)
    }
    pub fn byte(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }
    pub fn count(&mut self, max: usize) -> Option<usize> {
        let n = u32::from_le_bytes(self.array()?) as usize;
        (n <= max).then_some(n)
    }
    pub fn number(&mut self, min: f64, max: f64) -> Option<f64> {
        let value = f64::from_le_bytes(self.array()?);
        (min..=max).contains(&value).then_some(value)
    }
    pub fn vector(&mut self, limit: f64) -> Option<Vec3> {
        Some(Vec3::new(
            self.number(-limit, limit)?,
            self.number(-limit, limit)?,
            self.number(-limit, limit)?,
        ))
    }
    pub fn body(&mut self) -> Option<Body> {
        Body::from_id(self.byte()?)
    }
    pub fn optional<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        match self.byte()? {
            0 => Some(None),
            1 => Some(Some(read(self)?)),
            _ => None,
        }
    }
}
