//! A single queue of calls, agents and outstanding frame waits for each transport loop.

use crate::rpc::{host::Waits, hub::Hub};

pub(crate) struct Controller<D> {
    pub hub: Hub,
    pub lab: D,
    pub state: Waits,
}

impl<D> Controller<D> {
    pub fn new(lab: D) -> Self {
        Self {
            hub: Hub::new(),
            lab,
            state: Waits::default(),
        }
    }
}
