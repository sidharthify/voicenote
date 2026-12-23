// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Media::Audio::Apo::{APO_BUFFER_FLAGS, IAudioMediaType_Impl};
use windows::Win32::Media::Audio::WAVEFORMATEX;
use windows::core::{Error, Ref, Result, implement};

#[implement(IAudioMediaType)]
struct Format(UNCOMPRESSEDAUDIOFORMAT);

impl IAudioMediaType_Impl for Format_Impl {
    fn IsCompressedFormat(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn IsEqual(&self, _other: Ref<IAudioMediaType>) -> Result<u32> {
        Err(Error::from(E_NOTIMPL))
    }

    fn GetAudioFormat(&self) -> *mut WAVEFORMATEX {
        ptr::null_mut()
    }

    fn GetUncompressedAudioFormat(&self, format: *mut UNCOMPRESSEDAUDIOFORMAT) -> Result<()> {
        unsafe { *format = self.0 };
        Ok(())
    }
}

fn format(channels: u32, bytes: u32) -> IAudioMediaType {
    Format(UNCOMPRESSEDAUDIOFORMAT {
        guidFormatType: FLOAT,
        dwSamplesPerFrame: channels,
        dwBytesPerSampleContainer: bytes,
        dwValidBitsPerSample: bytes * 8,
        fFramesPerSecond: 48_000.0,
        dwChannelMask: 0,
    })
    .into()
}

fn factory() -> IClassFactory {
    let mut out = ptr::null_mut();
    unsafe {
        DllGetClassObject(&CLSID, &IClassFactory::IID, &mut out)
            .ok()
            .unwrap();
        IClassFactory::from_raw(out)
    }
}

// stands in for the object windows puts around the plugin.
#[repr(C)]
struct Outer {
    table: &'static IUnknown_Vtbl,
    inner: *mut c_void,
    references: AtomicU32,
}

static OUTER_TABLE: IUnknown_Vtbl = IUnknown_Vtbl {
    QueryInterface: wrapped_query,
    AddRef: wrapped_add,
    Release: wrapped_release,
};

unsafe extern "system" fn wrapped_query(
    this: *mut c_void,
    interface: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        if *interface == IUnknown::IID {
            wrapped_add(this);
            *out = this;
            return S_OK;
        }
        let inner = (*this.cast::<Outer>()).inner;
        (table(inner).QueryInterface)(inner, interface, out)
    }
}

unsafe extern "system" fn wrapped_add(this: *mut c_void) -> u32 {
    unsafe {
        (*this.cast::<Outer>())
            .references
            .fetch_add(1, Ordering::Relaxed)
            + 1
    }
}

unsafe extern "system" fn wrapped_release(this: *mut c_void) -> u32 {
    unsafe {
        (*this.cast::<Outer>())
            .references
            .fetch_sub(1, Ordering::Relaxed)
            - 1
    }
}

#[test]
fn works_wrapped_the_way_windows_does_it() {
    let mut outer = Outer {
        table: &OUTER_TABLE,
        inner: ptr::null_mut(),
        references: AtomicU32::new(1),
    };
    let wrapper = (&raw mut outer).cast::<c_void>();
    let factory = factory();
    unsafe {
        let refused = (factory.vtable().CreateInstance)(
            factory.as_raw(),
            wrapper,
            &IAudioProcessingObject::IID,
            &mut outer.inner,
        );
        assert_eq!(refused, CLASS_E_NOAGGREGATION);
        (factory.vtable().CreateInstance)(
            factory.as_raw(),
            wrapper,
            &IUnknown::IID,
            &mut outer.inner,
        )
        .ok()
        .unwrap();

        let object: IAudioProcessingObject = IUnknown::from_raw_borrowed(&wrapper)
            .unwrap()
            .cast()
            .unwrap();
        assert_eq!(outer.references.load(Ordering::Relaxed), 2);
        let realtime: IAudioProcessingObjectRT = object.cast().unwrap();
        let _effects: IAudioSystemEffects = realtime.cast().unwrap();
        let identity: IUnknown = object.cast().unwrap();
        assert_eq!(identity.as_raw(), wrapper);
        assert!(object.cast::<IClassFactory>().is_err());
        drop((object, realtime, _effects, identity));
        assert_eq!(outer.references.load(Ordering::Relaxed), 1);
        assert_eq!((table(outer.inner).Release)(outer.inner), 0);
    }
}

#[test]
fn passes_the_mic_through() {
    unsafe {
        let object: IAudioProcessingObject = factory().CreateInstance(None).unwrap();
        object.Initialize(&[]).unwrap();
        let stereo = format(2, 4);
        assert!(object.IsInputFormatSupported(None, &stereo).is_ok());
        assert!(
            object
                .IsInputFormatSupported(&format(1, 4), &stereo)
                .is_err()
        );
        assert!(object.IsInputFormatSupported(None, &format(2, 2)).is_err());

        let configuration: IAudioProcessingObjectConfiguration = object.cast().unwrap();
        let descriptor = APO_CONNECTION_DESCRIPTOR {
            pFormat: std::mem::ManuallyDrop::new(Some(stereo)),
            u32MaxFrameCount: 480,
            ..Default::default()
        };
        let descriptors: [*const APO_CONNECTION_DESCRIPTOR; 1] = [&descriptor];
        configuration
            .LockForProcess(&descriptors, &descriptors)
            .unwrap();
        assert_eq!(object.GetInputChannelCount().unwrap(), 2);

        let realtime: IAudioProcessingObjectRT = object.cast().unwrap();
        let mut heard = vec![0.0_f32; 960];
        let spoken = vec![0.25_f32; 960];
        for (flags, expected) in [(BUFFER_VALID, 0.25), (BUFFER_SILENT, 0.0)] {
            let connection = |buffer: usize, flags: APO_BUFFER_FLAGS| APO_CONNECTION_PROPERTY {
                pBuffer: buffer,
                u32ValidFrameCount: 480,
                u32BufferFlags: flags,
                u32Signature: 0,
            };
            let input = connection(spoken.as_ptr() as usize, flags);
            let mut output = connection(heard.as_mut_ptr() as usize, BUFFER_VALID);
            let inputs: [*const APO_CONNECTION_PROPERTY; 1] = [&input];
            let mut outputs: [*mut APO_CONNECTION_PROPERTY; 1] = [&mut output];
            realtime.APOProcess(1, inputs.as_ptr(), 1, outputs.as_mut_ptr());
            assert_eq!(output.u32BufferFlags, flags);
            assert!(heard.iter().all(|&sample| sample == expected));
        }
        configuration.UnlockForProcess().unwrap();
    }
}

#[test]
fn has_the_id_voicenote_registers() {
    let id = format!("{{{CLSID:?}}}");
    assert!(id.eq_ignore_ascii_case(shared::CLSID));
}
