//! Physical springs scheduled by Bezel's motion painter. The pinned Bezel
//! catalog has easing curves but no spring solver; keep this adapter in tvapp.
use std::time::Instant;
#[derive(Clone)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    last: Instant,
}
impl Spring {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.,
            last: Instant::now(),
        }
    }
    pub fn reset(&mut self, value: f32) {
        *self = Self::new(value);
    }
    pub fn sample(&mut self, reduced: bool) -> f32 {
        self.sample_fast(reduced, 1.)
    }
    pub fn sample_fast(&mut self, reduced: bool, speed: f32) -> f32 {
        let dt = (self.last.elapsed().as_secs_f32() * speed).min(0.5);
        self.last = Instant::now();
        if reduced {
            self.value = self.target;
            self.velocity = 0.;
            return self.value;
        }
        let steps = (dt / 0.004).ceil().max(1.) as usize;
        for _ in 0..steps {
            let h = dt / steps as f32;
            self.velocity += (420. * (self.target - self.value) - 34. * self.velocity) * h;
            self.value += self.velocity * h;
        }
        if !self.active() {
            self.value = self.target;
            self.velocity = 0.;
        }
        self.value
    }
    pub fn active(&self) -> bool {
        (self.target - self.value).abs() > 0.0005 || self.velocity.abs() > 0.005
    }
}
