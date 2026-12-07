//! Microtask / Job Queue (M4).

use alloc::collections::VecDeque;
use crate::value::Value;

pub struct Job {
    pub callback: Value,
    pub args: alloc::vec::Vec<Value>,
}

#[derive(Default)]
pub struct JobQueue {
    queue: VecDeque<Job>,
}

impl JobQueue {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
        }
    }

    pub fn enqueue(&mut self, job: Job) {
        self.queue.push_back(job);
    }

    pub fn pop(&mut self) -> Option<Job> {
        self.queue.pop_front()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}
