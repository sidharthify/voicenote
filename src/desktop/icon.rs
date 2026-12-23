// SPDX-License-Identifier: GPL-3.0-or-later

use std::ptr;
use std::sync::LazyLock;

use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, SM_CXICON, SM_CXSMICON,
    SendMessageW, WM_SETICON,
};

// the icon the build script embeds in the executable.
pub const ID: u16 = 1;

static ICONS: LazyLock<[(u32, isize); 2]> = LazyLock::new(|| {
    [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)].map(|(kind, metric)| unsafe {
        let size = GetSystemMetrics(metric);
        let name = usize::from(ID) as *const u16;
        let module = GetModuleHandleW(ptr::null());
        let icon = LoadImageW(module, name, IMAGE_ICON, size, size, 0);
        (kind, icon as isize)
    })
});

// the title bar shows the small one, and switching between windows the big one.
pub fn show(window: u64) {
    for (kind, icon) in *ICONS {
        unsafe { SendMessageW(window as _, WM_SETICON, kind as usize, icon) };
    }
}
