//! A buffer mapped for reading back from the GPU: `MapRead::start` asks wgpu
//! to map a slice, and `state` says, without waiting, whether the map has
//! landed. The device's poll runs the callback that settles it, so a reader
//! that cannot wait polls and looks again later (fetch.rs, timing.rs, a
//! recording's ring), and one that can waits for it (`wait`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// Where a map for reading is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MapState {
    /// Asked for; the device has not finished with the buffer.
    Mapping = 1,
    /// Landed: the mapped range can be read, then the buffer unmapped.
    Mapped = 2,
    /// wgpu refused it.
    Failed = 3,
}

/// A slice's map for reading, in flight.
pub struct MapRead(Arc<AtomicU8>);

impl MapRead {
    /// Asks wgpu to map `slice` for reading.
    pub fn start(slice: wgpu::BufferSlice<'_>) -> MapRead {
        let state = Arc::new(AtomicU8::new(MapState::Mapping as u8));
        let settled = state.clone();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let to = if r.is_ok() {
                MapState::Mapped
            } else {
                MapState::Failed
            };
            settled.store(to as u8, Ordering::Release);
        });
        MapRead(state)
    }

    /// Where the map is now, without polling the device.
    pub fn state(&self) -> MapState {
        match self.0.load(Ordering::Acquire) {
            s if s == MapState::Mapped as u8 => MapState::Mapped,
            s if s == MapState::Failed as u8 => MapState::Failed,
            _ => MapState::Mapping,
        }
    }

    /// How the map went, once the device has been polled to the end of its work: `Err` names what failed.
    pub fn result(&self) -> Result<(), &'static str> {
        match self.state() {
            MapState::Mapped => Ok(()),
            MapState::Failed => Err("map buffer"),
            MapState::Mapping => Err("map callback"),
        }
    }

    /// Waits for the device to finish its work, then says how the map went (`result`).
    pub fn wait(&self, device: &wgpu::Device) -> Result<(), &'static str> {
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        self.result()
    }
}
