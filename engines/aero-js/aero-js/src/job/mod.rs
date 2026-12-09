//! Microtask / Job Queue (M4).

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use crate::value::Value;

pub struct Job {
    pub callback: Value,
    pub this_arg: Value,
    pub args: Vec<Value>,
    pub resolve_promise: Option<u32>,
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

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Job> {
        self.queue.iter()
    }
}
