// SPDX-License-Identifier: GPL-3.0-or-later

// the memory voicenote shares with its mic plugin, which windows runs inside
// its own audio process. voicenote keeps a ring filled with what others should
// hear and the plugin adds that to the mic. both sides include this file.

use std::ffi::c_void;
use std::io;
use std::ops::Deref;
use std::ptr;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
};
use windows_sys::core::{PCWSTR, w};

pub const CLSID: &str = "{45795e59-33d8-4bf7-9487-96c0ee3f3017}";
// goes up when the plugin or this layout changes, so an old plugin gets
// replaced and never reads memory it doesn't understand.
pub const VERSION: u32 = 1;
pub const RATE: u32 = 48_000;

const NAME: PCWSTR = w!("Global\\voicenote-mic-1");
const ACCESS: u32 = FILE_MAP_READ | FILE_MAP_WRITE;
// the system, the audio service and whoever is logged in.
const ALLOWED: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GRGW;;;IU)");
const FRAMES: usize = 1 << 14;

#[repr(C)]
pub struct Shared {
    written: AtomicU64,
    beat: AtomicU32,
    effect: AtomicU32,
    frames: [[AtomicU32; 2]; FRAMES],
}

impl Shared {
    // interleaved stereo at 48 khz.
    pub fn write(&self, samples: &[f32]) {
        let start = self.written();
        let (frames, _) = samples.as_chunks::<2>();
        for (index, frame) in (start..).zip(frames) {
            for (slot, sample) in self.slot(index).iter().zip(frame) {
                slot.store(sample.to_bits(), Ordering::Relaxed);
            }
        }
        self.written
            .store(start + frames.len() as u64, Ordering::Release);
    }

    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    pub fn frame(&self, index: u64) -> [f32; 2] {
        self.slot(index)
            .each_ref()
            .map(|sample| f32::from_bits(sample.load(Ordering::Relaxed)))
    }

    fn slot(&self, index: u64) -> &[AtomicU32; 2] {
        &self.frames[index as usize % FRAMES]
    }

    // the beat keeps changing while voicenote runs, so the plugin can tell when
    // it's gone and stop putting an effect on the mic.
    pub fn report(&self, effect: u32) {
        self.effect.store(effect, Ordering::Relaxed);
        self.beat.fetch_add(1, Ordering::Relaxed);
    }

    pub fn beat(&self) -> u32 {
        self.beat.load(Ordering::Relaxed)
    }

    pub fn effect(&self) -> u32 {
        self.effect.load(Ordering::Relaxed)
    }
}

pub struct View {
    mapping: HANDLE,
    shared: *const Shared,
}

// everything in the shared memory is atomic.
unsafe impl Send for View {}

impl View {
    // only a service may make a global name, so the plugin is the one that
    // creates the memory and voicenote opens it once it's there.
    pub fn create() -> io::Result<Self> {
        let mut descriptor = ptr::null_mut();
        let mapping = unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                ALLOWED,
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                &security,
                PAGE_READWRITE,
                0,
                size_of::<Shared>() as u32,
                NAME,
            );
            let error = io::Error::last_os_error();
            LocalFree(descriptor);
            if mapping.is_null() {
                return Err(error);
            }
            mapping
        };
        Self::map(mapping)
    }

    pub fn open() -> io::Result<Self> {
        let mapping = unsafe { OpenFileMappingW(ACCESS, 0, NAME) };
        if mapping.is_null() {
            return Err(io::Error::last_os_error());
        }
        Self::map(mapping)
    }

    fn map(mapping: HANDLE) -> io::Result<Self> {
        let address = unsafe { MapViewOfFile(mapping, ACCESS, 0, 0, size_of::<Shared>()) }.Value;
        if address.is_null() {
            let error = io::Error::last_os_error();
            unsafe { CloseHandle(mapping) };
            return Err(error);
        }
        Ok(Self {
            mapping,
            shared: address.cast(),
        })
    }
}

impl Deref for View {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        unsafe { &*self.shared }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let address = MEMORY_MAPPED_VIEW_ADDRESS {
            Value: self.shared.cast_mut().cast::<c_void>(),
        };
        unsafe {
            UnmapViewOfFile(address);
            CloseHandle(self.mapping);
        }
    }
}
