// SPDX-License-Identifier: GPL-3.0-or-later

#![cfg(windows)]

// the plugin windows loads for a mic, which microsoft calls an audio processing
// object. windows wraps it in an object of its own, and that kind of wrapping
// needs the com tables written by hand.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY,
    E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::Media::Audio::Apo::{
    APO_CONNECTION_DESCRIPTOR, APO_CONNECTION_PROPERTY, APO_FLAG, APO_FLAG_DEFAULT,
    APO_FLAG_INPLACE, APO_REG_PROPERTIES, APOERR_FORMAT_NOT_SUPPORTED, BUFFER_SILENT, BUFFER_VALID,
    IAudioMediaType, IAudioProcessingObject, IAudioProcessingObject_Vtbl,
    IAudioProcessingObjectConfiguration, IAudioProcessingObjectConfiguration_Vtbl,
    IAudioProcessingObjectRT, IAudioProcessingObjectRT_Vtbl, IAudioSystemEffects,
    IAudioSystemEffects_Vtbl, UNCOMPRESSEDAUDIOFORMAT,
};
use windows::Win32::System::Com::{CoTaskMemAlloc, IClassFactory, IClassFactory_Vtbl};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface};

#[path = "../../src/engine/effects.rs"]
mod effects;
// voicenote uses the parts the plugin doesn't.
#[allow(dead_code)]
#[path = "../../src/engine/shared.rs"]
mod shared;
mod voice;

use shared::View;
use voice::Voice;

const CLSID: GUID = GUID::from_u128(0x45795e59_33d8_4bf7_9487_96c0ee3f3017);
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

static OBJECTS: AtomicU32 = AtomicU32::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);

// an interface pointer is the address of one of the table fields. each table's
// functions know which field they belong to and step back from it to the start.
#[repr(C)]
struct Plugin {
    identity: &'static IUnknown_Vtbl,
    object: &'static IAudioProcessingObject_Vtbl,
    realtime: &'static IAudioProcessingObjectRT_Vtbl,
    configuration: &'static IAudioProcessingObjectConfiguration_Vtbl,
    effects: &'static IAudioSystemEffects_Vtbl,
    outer: *mut c_void,
    references: AtomicU32,
    stream: UnsafeCell<Stream>,
}

const OBJECT: usize = 1;
const REALTIME: usize = 2;
const CONFIGURATION: usize = 3;
const EFFECTS: usize = 4;

// what a stream needs while it runs. windows never locks or unlocks a stream
// while it's processing, so only one thread is ever in here.
struct Stream {
    channels: usize,
    voice: Option<(View, Voice)>,
}

static IDENTITY_TABLE: IUnknown_Vtbl = IUnknown_Vtbl {
    QueryInterface: identity_query,
    AddRef: identity_add,
    Release: identity_release,
};

static OBJECT_TABLE: IAudioProcessingObject_Vtbl = IAudioProcessingObject_Vtbl {
    base__: delegate::<OBJECT>(),
    Reset: reset,
    GetLatency: latency,
    GetRegistrationProperties: registration,
    Initialize: initialize,
    IsInputFormatSupported: format_supported,
    IsOutputFormatSupported: format_supported,
    GetInputChannelCount: channel_count,
};

static REALTIME_TABLE: IAudioProcessingObjectRT_Vtbl = IAudioProcessingObjectRT_Vtbl {
    base__: delegate::<REALTIME>(),
    APOProcess: process,
    CalcInputFrames: same_frames,
    CalcOutputFrames: same_frames,
};

static CONFIGURATION_TABLE: IAudioProcessingObjectConfiguration_Vtbl =
    IAudioProcessingObjectConfiguration_Vtbl {
        base__: delegate::<CONFIGURATION>(),
        LockForProcess: lock,
        UnlockForProcess: unlock,
    };

static EFFECTS_TABLE: IAudioSystemEffects_Vtbl = IAudioSystemEffects_Vtbl {
    base__: delegate::<EFFECTS>(),
};

static FACTORY_TABLE: IClassFactory_Vtbl = IClassFactory_Vtbl {
    base__: IUnknown_Vtbl {
        QueryInterface: factory_query,
        AddRef: factory_count,
        Release: factory_count,
    },
    CreateInstance: create,
    LockServer: lock_server,
};

static FACTORY: &IClassFactory_Vtbl = &FACTORY_TABLE;

unsafe fn plugin<'a, const FIELD: usize>(this: *mut c_void) -> &'a Plugin {
    unsafe { &*this.cast::<*const c_void>().sub(FIELD).cast() }
}

unsafe fn table<'a>(object: *mut c_void) -> &'a IUnknown_Vtbl {
    unsafe { &**object.cast::<*const IUnknown_Vtbl>() }
}

// every interface but the plugin's own identity belongs to whatever object
// wraps it, so those three calls go there.
const fn delegate<const FIELD: usize>() -> IUnknown_Vtbl {
    IUnknown_Vtbl {
        QueryInterface: outer_query::<FIELD>,
        AddRef: outer_add::<FIELD>,
        Release: outer_release::<FIELD>,
    }
}

unsafe extern "system" fn outer_query<const FIELD: usize>(
    this: *mut c_void,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        let outer = plugin::<FIELD>(this).outer;
        (table(outer).QueryInterface)(outer, interface, out)
    }
}

unsafe extern "system" fn outer_add<const FIELD: usize>(this: *mut c_void) -> u32 {
    unsafe {
        let outer = plugin::<FIELD>(this).outer;
        (table(outer).AddRef)(outer)
    }
}

unsafe extern "system" fn outer_release<const FIELD: usize>(this: *mut c_void) -> u32 {
    unsafe {
        let outer = plugin::<FIELD>(this).outer;
        (table(outer).Release)(outer)
    }
}

unsafe extern "system" fn identity_query(
    this: *mut c_void,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if interface.is_null() || out.is_null() {
        return E_POINTER;
    }
    let interfaces = [
        IUnknown::IID,
        IAudioProcessingObject::IID,
        IAudioProcessingObjectRT::IID,
        IAudioProcessingObjectConfiguration::IID,
        IAudioSystemEffects::IID,
    ];
    unsafe {
        let Some(field) = interfaces.iter().position(|each| *each == *interface) else {
            *out = ptr::null_mut();
            return E_NOINTERFACE;
        };
        let found = this.cast::<*const c_void>().add(field).cast();
        (table(found).AddRef)(found);
        *out = found;
    }
    S_OK
}

unsafe extern "system" fn identity_add(this: *mut c_void) -> u32 {
    let references = unsafe { &plugin::<0>(this).references };
    references.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn identity_release(this: *mut c_void) -> u32 {
    let references = unsafe { &plugin::<0>(this).references };
    let left = references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(unsafe { Box::from_raw(this.cast::<Plugin>()) });
        OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
    left
}

unsafe extern "system" fn reset(_this: *mut c_void) -> HRESULT {
    S_OK
}

unsafe extern "system" fn latency(_this: *mut c_void, time: *mut i64) -> HRESULT {
    if time.is_null() {
        return E_POINTER;
    }
    unsafe { *time = 0 };
    S_OK
}

unsafe extern "system" fn registration(
    _this: *mut c_void,
    out: *mut *mut APO_REG_PROPERTIES,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let mut name = [0; 256];
    for (slot, unit) in name.iter_mut().zip("voicenote".encode_utf16()) {
        *slot = unit;
    }
    unsafe {
        let properties = CoTaskMemAlloc(size_of::<APO_REG_PROPERTIES>()).cast();
        *out = properties;
        if properties.is_null() {
            return E_OUTOFMEMORY;
        }
        properties.write(APO_REG_PROPERTIES {
            clsid: CLSID,
            Flags: APO_FLAG(APO_FLAG_INPLACE.0 | APO_FLAG_DEFAULT.0),
            szFriendlyName: name,
            szCopyrightInfo: name,
            u32MajorVersion: 1,
            u32MinorVersion: 0,
            u32MinInputConnections: 1,
            u32MaxInputConnections: 1,
            u32MinOutputConnections: 1,
            u32MaxOutputConnections: 1,
            u32MaxInstances: u32::MAX,
            u32NumAPOInterfaces: 1,
            iidAPOInterfaceList: [IAudioProcessingObject::IID],
        });
    }
    S_OK
}

unsafe extern "system" fn initialize(_this: *mut c_void, _size: u32, _data: *const u8) -> HRESULT {
    S_OK
}

unsafe fn read_format(format: *mut c_void) -> Option<UNCOMPRESSEDAUDIOFORMAT> {
    let mut read = UNCOMPRESSEDAUDIOFORMAT::default();
    unsafe {
        IAudioMediaType::from_raw_borrowed(&format)?
            .GetUncompressedAudioFormat(&mut read)
            .ok()?;
    }
    Some(read)
}

// it takes any rate and channel count as long as both ends are the same float
// format.
unsafe extern "system" fn format_supported(
    _this: *mut c_void,
    opposite: *mut c_void,
    requested: *mut c_void,
    supported: *mut *mut c_void,
) -> HRESULT {
    if requested.is_null() || supported.is_null() {
        return E_POINTER;
    }
    unsafe {
        *supported = ptr::null_mut();
        let fits = read_format(requested).is_some_and(|format| {
            format.guidFormatType == FLOAT
                && format.dwBytesPerSampleContainer == 4
                && read_format(opposite).is_none_or(|opposite| {
                    opposite.dwSamplesPerFrame == format.dwSamplesPerFrame
                        && opposite.fFramesPerSecond == format.fFramesPerSecond
                })
        });
        if !fits {
            return APOERR_FORMAT_NOT_SUPPORTED;
        }
        (table(requested).AddRef)(requested);
        *supported = requested;
    }
    S_OK
}

unsafe extern "system" fn channel_count(this: *mut c_void, count: *mut u32) -> HRESULT {
    if count.is_null() {
        return E_POINTER;
    }
    unsafe { *count = (*plugin::<OBJECT>(this).stream.get()).channels as u32 };
    S_OK
}

// without the shared memory the mic still works, it just passes through.
unsafe extern "system" fn lock(
    this: *mut c_void,
    inputs: u32,
    input: *const *const APO_CONNECTION_DESCRIPTOR,
    _outputs: u32,
    _output: *const *const APO_CONNECTION_DESCRIPTOR,
) -> HRESULT {
    if inputs == 0 || input.is_null() {
        return E_INVALIDARG;
    }
    unsafe {
        let format = (**input).pFormat.as_ref().map(Interface::as_raw);
        let Some(format) = format.and_then(|format| read_format(format)) else {
            return APOERR_FORMAT_NOT_SUPPORTED;
        };
        let channels = format.dwSamplesPerFrame as usize;
        *plugin::<CONFIGURATION>(this).stream.get() = Stream {
            channels,
            voice: View::create().ok().map(|view| {
                let voice = Voice::new(&view, channels, format.fFramesPerSecond);
                (view, voice)
            }),
        };
    }
    S_OK
}

unsafe extern "system" fn unlock(this: *mut c_void) -> HRESULT {
    unsafe { (*plugin::<CONFIGURATION>(this).stream.get()).voice = None };
    S_OK
}

unsafe extern "system" fn process(
    this: *mut c_void,
    inputs: u32,
    input: *const *const APO_CONNECTION_PROPERTY,
    outputs: u32,
    output: *mut *mut APO_CONNECTION_PROPERTY,
) {
    if inputs == 0 || outputs == 0 {
        return;
    }
    unsafe {
        let (input, output) = (&**input, &mut **output);
        output.u32ValidFrameCount = input.u32ValidFrameCount;
        output.u32BufferFlags = input.u32BufferFlags;
        if input.pBuffer == 0 || output.pBuffer == 0 {
            return;
        }
        let stream = &mut *plugin::<REALTIME>(this).stream.get();
        let count = input.u32ValidFrameCount as usize * stream.channels;
        let from = input.pBuffer as *const f32;
        let to = output.pBuffer as *mut f32;
        if input.u32BufferFlags == BUFFER_SILENT {
            ptr::write_bytes(to, 0, count);
        } else {
            ptr::copy(from, to, count);
        }
        if let Some((view, voice)) = &mut stream.voice
            && voice.mix(view, slice::from_raw_parts_mut(to, count))
        {
            output.u32BufferFlags = BUFFER_VALID;
        }
    }
}

unsafe extern "system" fn same_frames(_this: *mut c_void, frames: u32) -> u32 {
    frames
}

unsafe extern "system" fn factory_query(
    this: *mut c_void,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if interface.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe {
        let known = [IUnknown::IID, IClassFactory::IID].contains(&*interface);
        *out = if known { this } else { ptr::null_mut() };
        if known { S_OK } else { E_NOINTERFACE }
    }
}

// the factory is a static, so there's nothing to count.
unsafe extern "system" fn factory_count(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn create(
    _this: *mut c_void,
    outer: *mut c_void,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if interface.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe {
        *out = ptr::null_mut();
        if !outer.is_null() && *interface != IUnknown::IID {
            return CLASS_E_NOAGGREGATION;
        }
        let plugin = Box::into_raw(Box::new(Plugin {
            identity: &IDENTITY_TABLE,
            object: &OBJECT_TABLE,
            realtime: &REALTIME_TABLE,
            configuration: &CONFIGURATION_TABLE,
            effects: &EFFECTS_TABLE,
            outer,
            references: AtomicU32::new(1),
            stream: UnsafeCell::new(Stream {
                channels: 1,
                voice: None,
            }),
        }));
        OBJECTS.fetch_add(1, Ordering::AcqRel);
        if outer.is_null() {
            (*plugin).outer = plugin.cast();
        }
        let result = identity_query(plugin.cast(), interface, out);
        identity_release(plugin.cast());
        result
    }
}

unsafe extern "system" fn lock_server(_this: *mut c_void, lock: BOOL) -> HRESULT {
    if lock.as_bool() {
        LOCKS.fetch_add(1, Ordering::AcqRel);
    } else {
        LOCKS.fetch_sub(1, Ordering::AcqRel);
    }
    S_OK
}

/// # Safety
/// Windows calls this with pointers to a class id, an interface id and a place
/// for the result.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if class.is_null() || unsafe { *class } != CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    unsafe { factory_query((&raw const FACTORY).cast_mut().cast(), interface, out) }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    let used = OBJECTS.load(Ordering::Acquire) + LOCKS.load(Ordering::Acquire);
    if used == 0 { S_OK } else { S_FALSE }
}

#[cfg(test)]
mod tests;
