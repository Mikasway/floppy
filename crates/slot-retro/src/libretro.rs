use std::cell::Cell;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::Library;

use crate::card_file::CardFile;
use crate::core::{AvInfo, ButtonMask, CoreError, RetroCore, GBA_H, GBA_W};
use crate::ffi::*;
use crate::hardware::{HardwareTarget, HardwareVideo, HwRenderCallback, SET_HW_RENDER, SET_SYSTEM_AV_INFO};
use crate::link::Link;
use crate::rumble::Rumble;

const VIDEO_BYTES: usize = (GBA_W * GBA_H * 4) as usize;

static LIVE: AtomicBool = AtomicBool::new(false);

/// Whether a core is loaded. Some write their saves by themselves, the last ones as they unload.
pub fn core_loaded() -> bool {
    LIVE.load(Ordering::SeqCst)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum PixelFormat {
    Xrgb8888,
    Rgb565,
}

struct Host {
    video: Vec<u8>,
    format: PixelFormat,
    hardware: Option<HardwareVideo>,
    audio: Vec<i16>,
    inputs: [u16; 2],
    system_dir: CString,
    save_dir: CString,
    rumble: Rumble,
    asked_for_rumble: bool,
    closed_itself: bool,
    aspect: f32,
    fit_tick: u32,
    skipping: bool,
    answers_av: bool,
    /// Every frame goes to the video pass at its own size, even one that fits the 240x160
    /// buffer (the Game Gear's 160x144 on a console's screen).
    whole_frames: bool,
    disk: Option<DiskControl>,
    /// Left stick x, y, right stick x, y, in libretro's -32768..32767.
    sticks: [i16; 4],
    netpacket: Option<NetpacketCallback>,
    net: Link,
    net_peer: Option<u16>,
    audio_status: Option<AudioBufferStatusFn>,
    options: std::collections::HashMap<String, std::ffi::CString>,
    options_dirty: bool,
    declared: std::collections::HashMap<String, Vec<String>>,
    /// The core's SET_MEMORY_MAPS descriptors, read for RetroAchievements and dropped at unload.
    memory: Vec<MemoryDescriptor>,
    /// What the core calls each declared option (the text before its values).
    declared_desc: std::collections::HashMap<String, String>,
    /// Each declared option's first value, libretro's default, answered to GET_VARIABLE for a
    /// key the preset leaves out (a core may keep a global at 0 instead of its own default).
    /// Kept here so the pointer handed to the core lives until the next SET_VARIABLES.
    declared_default: std::collections::HashMap<String, CString>,
    /// A frame size kept whole in `video` instead of fitted to 240x160 (a DS core's two
    /// screens, 256x384), set before the game loads.
    native: Option<(u32, u32)>,
    /// The touch screen's point held down, in the bottom screen's pixels, read back as the
    /// libretro pointer.
    touch: Option<(u8, u8)>,
}

thread_local! {
    static ACTIVE: Cell<*mut Host> = const { Cell::new(ptr::null_mut()) };
}

struct Active<'a>(PhantomData<&'a mut Host>);

impl Active<'_> {
    fn bind(host: &mut Host) -> Active<'_> {
        ACTIVE.with(|a| a.set(host as *mut Host));
        Active(PhantomData)
    }
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        ACTIVE.with(|a| a.set(ptr::null_mut()));
    }
}

unsafe fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    let p = ACTIVE.with(|a| a.get());
    if p.is_null() {
        return None;
    }
    Some(f(&mut *p))
}

unsafe extern "C" fn log_noop(_level: c_uint, _fmt: *const c_char) {}

unsafe extern "C" fn set_rumble_state(port: c_uint, effect: c_uint, strength: u16) -> bool {
    with_host(|h| h.rumble.set(port, effect, strength)).unwrap_or(false)
}

unsafe extern "C" fn current_framebuffer() -> usize {
    with_host(|h| h.hardware.as_ref().filter(|v| v.ready)
        .map_or(0, |v| v.target.framebuffer() as usize)).unwrap_or(0)
}

unsafe extern "C" fn hardware_proc(name: *const c_char) -> Option<unsafe extern "C" fn()> {
    if name.is_null() {
        return None;
    }
    with_host(|h| h.hardware.as_ref().filter(|v| v.ready)
        .and_then(|v| v.target.proc_address(CStr::from_ptr(name)))).flatten()
}

fn framebuffer_size(geometry: &GameGeometry) -> (u32, u32) {
    (geometry.max_width.max(geometry.base_width), geometry.max_height.max(geometry.base_height))
}

unsafe extern "C" fn environment(cmd: c_uint, data: *mut c_void) -> bool {
    match cmd {
        GET_CAN_DUPE => {
            if data.is_null() {
                return false;
            }
            *(data as *mut bool) = true;
            true
        }
        SET_PIXEL_FORMAT => {
            if data.is_null() {
                return false;
            }
            let want = match *(data as *const c_uint) {
                PIXEL_FORMAT_XRGB8888 => PixelFormat::Xrgb8888,
                PIXEL_FORMAT_RGB565 => PixelFormat::Rgb565,
                _ => return false,
            };
            with_host(|h| h.format = want).is_some()
        }
        SET_HW_RENDER if !data.is_null() => {
            let request = &mut *data.cast::<HwRenderCallback>();
            with_host(|h| {
                let Some(video) = &mut h.hardware else { return false; };
                if !video.accept(*request) {
                    return false;
                }
                request.get_current_framebuffer = Some(current_framebuffer);
                request.get_proc_address = Some(hardware_proc);
                true
            }).unwrap_or(false)
        }
        SET_SYSTEM_AV_INFO if !data.is_null() => {
            let av = &*data.cast::<SystemAvInfo>();
            let size = framebuffer_size(&av.geometry);
            with_host(|h| {
                let Some(video) = h.hardware.as_mut().filter(|v| v.ready) else { return false; };
                if video.timing != (av.timing.fps, av.timing.sample_rate) || !HardwareVideo::fits(size)
                    || (video.size != size && video.target.resize(size).is_err())
                {
                    return false;
                }
                video.size = size;
                h.aspect = av.geometry.aspect_ratio;
                true
            }).unwrap_or(false)
        }
        GET_SYSTEM_DIRECTORY | GET_SAVE_DIRECTORY => {
            if data.is_null() {
                return false;
            }
            with_host(|h| {
                let dir = if cmd == GET_SYSTEM_DIRECTORY {
                    &h.system_dir
                } else {
                    &h.save_dir
                };
                *(data as *mut *const c_char) = dir.as_ptr();
                true
            })
            .unwrap_or(false)
        }
        GET_VARIABLE => {
            if data.is_null() {
                return false;
            }
            let var = &mut *(data as *mut Variable);
            if var.key.is_null() {
                return false;
            }
            let Ok(key) = std::ffi::CStr::from_ptr(var.key).to_str() else {
                return false;
            };
            with_host(
                |h| match h.options.get(key).or_else(|| h.declared_default.get(key)) {
                    Some(value) => {
                        var.value = value.as_ptr();
                        true
                    }
                    None => {
                        var.value = ptr::null();
                        false
                    }
                },
            )
            .unwrap_or(false)
        }
        GET_VARIABLE_UPDATE => {
            if data.is_null() {
                return false;
            }
            with_host(|h| {
                *(data as *mut bool) = h.options_dirty;
                h.options_dirty = false;
                true
            })
            .unwrap_or(false)
        }
        SET_VARIABLES => {
            if data.is_null() {
                return with_host(|h| {
                    h.declared.clear();
                    h.declared_desc.clear();
                    h.declared_default.clear();
                })
                .is_some();
            }
            let mut list = std::collections::HashMap::new();
            let mut descs = std::collections::HashMap::new();
            let mut p = data as *const Variable;
            for _ in 0..4096 {
                let var = &*p;
                if var.key.is_null() {
                    break;
                }
                let Ok(key) = std::ffi::CStr::from_ptr(var.key).to_str() else {
                    break;
                };
                let declared = match var.value.is_null() {
                    true => None,
                    false => std::ffi::CStr::from_ptr(var.value).to_str().ok(),
                };
                if let Some((desc, _)) = declared.and_then(|v| v.split_once(';')) {
                    descs.insert(key.to_string(), desc.trim().to_string());
                }
                let values = if var.value.is_null() {
                    Vec::new()
                } else {
                    std::ffi::CStr::from_ptr(var.value)
                        .to_str()
                        .ok()
                        .and_then(|v| v.split_once(';'))
                        .map(|(_, values)| {
                            values
                                .trim()
                                .split('|')
                                .map(|s| s.trim().to_string())
                                .collect()
                        })
                        .unwrap_or_default()
                };
                list.insert(key.to_string(), values);
                p = p.add(1);
            }
            let defaults = list
                .iter()
                .filter_map(|(k, v): (&String, &Vec<String>)| {
                    Some((k.clone(), CString::new(v.first()?.as_str()).ok()?))
                })
                .collect();
            with_host(|h| {
                h.declared = list;
                h.declared_desc = descs;
                h.declared_default = defaults;
                log_declared(&h.declared, &h.options);
            })
            .is_some()
        }
        GET_RUMBLE_INTERFACE => {
            if data.is_null() {
                return false;
            }
            with_host(|h| {
                h.asked_for_rumble = true;
                (*(data as *mut RumbleInterface)).set_rumble_state = set_rumble_state;
            })
            .is_some()
        }
        // The game has an end of its own, or cannot go on.
        SHUTDOWN => with_host(|h| h.closed_itself = true).is_some(),
        GET_LOG_INTERFACE => {
            if data.is_null() {
                return false;
            }
            (*(data as *mut LogCallback)).log = log_noop as *const c_void;
            true
        }
        SET_AUDIO_BUFFER_STATUS_CALLBACK => {
            if data.is_null() {
                return with_host(|h| h.audio_status = None).is_some();
            }
            let cb = std::ptr::read(data as *const AudioBufferStatusCallback);
            with_host(|h| h.audio_status = cb.callback).is_some()
        }
        // The console cores draw every frame unless asked not to: told the frames fast forward
        // runs past go unseen, they skip drawing them, which is most of what fast forward gains.
        GET_AUDIO_VIDEO_ENABLE => {
            let Some(Some(skipping)) = with_host(|h| h.answers_av.then_some(h.skipping)) else {
                return false;
            };
            if !data.is_null() {
                let video = if skipping { 0 } else { AV_ENABLE_VIDEO };
                *(data as *mut c_int) = video | AV_ENABLE_AUDIO;
            }
            true
        }
        GET_DISK_CONTROL_INTERFACE_VERSION => {
            if data.is_null() {
                return false;
            }
            *(data as *mut c_uint) = 1;
            true
        }
        // The extended interface starts with the plain one, which is all slot uses.
        SET_DISK_CONTROL_INTERFACE | SET_DISK_CONTROL_EXT_INTERFACE => {
            if data.is_null() {
                return with_host(|h| h.disk = None).is_some();
            }
            let control = std::ptr::read(data as *const DiskControl);
            with_host(|h| h.disk = Some(control)).is_some()
        }
        SET_NETPACKET_INTERFACE => {
            if data.is_null() {
                return with_host(|h| h.netpacket = None).is_some();
            }
            with_host(|h| {
                h.netpacket = Some(std::ptr::read(data as *const NetpacketCallback));
            })
            .is_some()
        }
        SET_MEMORY_MAPS => {
            if data.is_null() {
                return false;
            }
            let map = &*(data as *const MemoryMap);
            if map.num_descriptors > 1024 || (map.num_descriptors != 0 && map.descriptors.is_null())
            {
                return false;
            }
            with_host(|h| {
                h.memory = if map.num_descriptors == 0 {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(map.descriptors, map.num_descriptors as usize)
                        .to_vec()
                };
            })
            .is_some()
        }
        _ => false,
    }
}

unsafe extern "C" fn netpacket_send(
    _flags: c_int,
    buf: *const c_void,
    len: usize,
    _client_id: u16,
) {
    if buf.is_null() || len == 0 {
        return;
    }
    let bytes = std::slice::from_raw_parts(buf as *const u8, len).to_vec();
    with_host(|h| h.net.push_outbound(bytes));
}

unsafe extern "C" fn netpacket_poll_receive() {
    let Some((receive, net, client_id)) = with_host(|h| {
        let receive = h.netpacket.as_ref().and_then(|cb| cb.receive)?;
        let client_id = h.net_peer?;
        Some((receive, h.net.clone(), client_id))
    })
    .flatten() else {
        return;
    };
    if !net.is_active() {
        return;
    }
    while let Some(packet) = net.take_inbound() {
        receive(packet.as_ptr() as *const c_void, packet.len(), client_id);
    }
}

unsafe fn begin_link(client_id: u16) {
    let Some(start) = with_host(|h| h.netpacket.as_ref().and_then(|cb| cb.start)).flatten() else {
        return;
    };
    start(client_id, netpacket_send, netpacket_poll_receive);

    let peer = 1u16.wrapping_sub(client_id);
    let connected = with_host(|h| {
        h.net.set_active(true);
        h.net_peer = Some(peer);
        h.netpacket.as_ref().and_then(|cb| cb.connected)
    })
    .flatten();
    if let Some(connected) = connected {
        connected(peer);
    }
}

unsafe fn halt_link() {
    let Some((stop, peer, disconnected)) = with_host(|h| {
        let stop = h.netpacket.as_ref().and_then(|cb| cb.stop);
        let peer = h.net_peer.take();
        let disconnected = h.netpacket.as_ref().and_then(|cb| cb.disconnected);
        (stop, peer, disconnected)
    }) else {
        return;
    };
    if let (Some(peer), Some(disconnected)) = (peer, disconnected) {
        disconnected(peer);
    }
    if let Some(stop) = stop {
        stop();
    }
}

unsafe fn drain_link() {
    let Some((receive, poll, net, client_id)) = with_host(|h| {
        let cb = h.netpacket.as_ref()?;
        let client_id = h.net_peer?;
        Some((cb.receive, cb.poll, h.net.clone(), client_id))
    })
    .flatten() else {
        return;
    };
    if !net.is_active() {
        return;
    }
    if let Some(receive) = receive {
        while let Some(packet) = net.take_inbound() {
            receive(packet.as_ptr() as *const c_void, packet.len(), client_id);
        }
    }
    if let Some(poll) = poll {
        poll();
    }
}

unsafe fn report_audio_status(skip: bool) {
    let Some(status) = with_host(|h| h.audio_status).flatten() else {
        return;
    };
    status(true, if skip { 0 } else { 100 }, skip);
}

unsafe extern "C" fn video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if data.is_null() {
        return;
    }
    // RETRO_HW_FRAME_BUFFER_VALID is a marker, never a pixel pointer.
    if data as usize == usize::MAX {
        with_host(|h| hardware_frame(h, width, height));
        return;
    }
    with_host(|h| {
        if h.hardware.as_ref().is_some_and(|v| v.ready) {
            return;
        }
        if let Some((cols, rows)) = h.native {
            if !h.skipping {
                video_native(h, data as *const u8, width, height, pitch, cols, rows);
            }
            return;
        }
        if width > GBA_W || height > GBA_H || h.whole_frames {
            // A frame fast forward runs past is never shown: copying it would cost as much as
            // the core took to draw it, so fast forward would gain nothing.
            if h.skipping {
                return;
            }
            // A home console: kept whole for the video pass, and fitted into the 240x160 buffer
            // (rarely, while the video pass draws) for thumbnails, stills and the rewind strip.
            h.fit_tick = h.fit_tick.wrapping_add(1);
            if !crate::core::hires_used() || h.fit_tick.is_multiple_of(6) {
                video_fit(h, h.format, data as *const u8, width as usize, height as usize, pitch);
            }
            video_publish(h, data as *const u8, width as usize, height as usize, pitch);
            return;
        }
        let cols = width.min(GBA_W) as usize;
        let rows = height.min(GBA_H) as usize;
        let ox = (GBA_W as usize - cols) / 2;
        let oy = (GBA_H as usize - rows) / 2;
        if cols != GBA_W as usize || rows != GBA_H as usize {
            h.video.fill(0);
        }
        for y in 0..rows {
            let src = (data as *const u8).add(y * pitch);
            let row = ((y + oy) * GBA_W as usize + ox) * 4;
            match h.format {
                PixelFormat::Xrgb8888 => {
                    ptr::copy_nonoverlapping(src, h.video.as_mut_ptr().add(row), cols * 4);
                }
                PixelFormat::Rgb565 => {
                    for x in 0..cols {
                        let p = ptr::read_unaligned((src as *const u16).add(x));
                        let r = ((p >> 11) & 0x1f) as u8;
                        let g = ((p >> 5) & 0x3f) as u8;
                        let b = (p & 0x1f) as u8;
                        let o = row + x * 4;
                        h.video[o] = (b << 3) | (b >> 2);
                        h.video[o + 1] = (g << 2) | (g >> 4);
                        h.video[o + 2] = (r << 3) | (r >> 2);
                        h.video[o + 3] = 0;
                    }
                }
            }
        }
    });
}

/// A frame kept at the size the core was opened for, the top-left of a different one.
unsafe fn video_native(
    h: &mut Host,
    data: *const u8,
    width: c_uint,
    height: c_uint,
    pitch: usize,
    native_w: u32,
    native_h: u32,
) {
    let bpp = match h.format {
        PixelFormat::Xrgb8888 => 4,
        PixelFormat::Rgb565 => 2,
    };
    // A pitch shorter than a row would read each row into the next one, or past the frame.
    if pitch < width as usize * bpp {
        return;
    }
    let cols = width.min(native_w) as usize;
    let rows = height.min(native_h) as usize;
    if cols != native_w as usize || rows != native_h as usize {
        h.video.fill(0);
    }
    for y in 0..rows {
        let src = data.add(y * pitch);
        let row = y * native_w as usize * 4;
        match h.format {
            PixelFormat::Xrgb8888 => {
                ptr::copy_nonoverlapping(src, h.video.as_mut_ptr().add(row), cols * 4);
            }
            PixelFormat::Rgb565 => {
                for x in 0..cols {
                    let p = ptr::read_unaligned((src as *const u16).add(x));
                    let r = ((p >> 11) & 0x1f) as u8;
                    let g = ((p >> 5) & 0x3f) as u8;
                    let b = (p & 0x1f) as u8;
                    let o = row + x * 4;
                    h.video[o] = (b << 3) | (b >> 2);
                    h.video[o + 1] = (g << 2) | (g >> 4);
                    h.video[o + 2] = (r << 3) | (r >> 2);
                    h.video[o + 3] = 0;
                }
            }
        }
    }
}

/// Keeps the frame at its own size for the renderer, as BGRA, next to the fitted copy.
unsafe fn video_publish(h: &Host, data: *const u8, width: usize, height: usize, pitch: usize) {
    if width == 0 || height == 0 || width > 1024 || height > 1024 {
        return;
    }
    crate::core::hires_publish(width as u32, height as u32, |out| {
        for y in 0..height {
            let row = data.add(y * pitch);
            let dst = &mut out[y * width * 4..(y + 1) * width * 4];
            match h.format {
                PixelFormat::Xrgb8888 => {
                    ptr::copy_nonoverlapping(row, dst.as_mut_ptr(), width * 4);
                }
                PixelFormat::Rgb565 => {
                    for x in 0..width {
                        let p = ptr::read_unaligned((row as *const u16).add(x)) as u32;
                        let (r5, g6, b5) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
                        dst[x * 4] = ((b5 << 3) | (b5 >> 2)) as u8;
                        dst[x * 4 + 1] = ((g6 << 2) | (g6 >> 4)) as u8;
                        dst[x * 4 + 2] = ((r5 << 3) | (r5 >> 2)) as u8;
                        dst[x * 4 + 3] = 255;
                    }
                }
            }
        }
    });
}

fn hardware_frame(h: &mut Host, width: u32, height: u32) {
    let Some(video) = h.hardware.as_mut().filter(|v| v.ready) else { return; };
    if h.skipping || width == 0 || height == 0 || width > video.size.0 || height > video.size.1 {
        return;
    }
    let bottom_left = video.callback.is_some_and(|request| request.bottom_left_origin);
    h.fit_tick = h.fit_tick.wrapping_add(1);
    let fits = !crate::core::hires_used() || h.fit_tick.is_multiple_of(6);
    if video.target.present(width, height, bottom_left) {
        let (ow, oh) = fitted_size(h.aspect);
        let small = match fits {
            true => video.target.read_small((width, height), bottom_left, (ow as u32, oh as u32)),
            false => None,
        };
        if let Some(small) = small.filter(|s| s.len() == ow * oh * 4) {
            let (ox, oy) = ((GBA_W as usize - ow) / 2, (GBA_H as usize - oh) / 2);
            h.video.fill(0);
            for (y, row) in small.chunks_exact(ow * 4).enumerate() {
                let at = ((y + oy) * GBA_W as usize + ox) * 4;
                h.video[at..at + ow * 4].copy_from_slice(row);
            }
        }
        return;
    }
    let pitch = width as usize * 4;
    let rows = height as usize;
    video.pixels.resize(pitch * rows, 0);
    if !video.target.read_rgba(width, height, &mut video.pixels) {
        return;
    }
    let mut pixels = std::mem::take(&mut video.pixels);
    if bottom_left {
        for row in 0..rows / 2 {
            let (upper, lower) = pixels.split_at_mut((rows - 1 - row) * pitch);
            upper[row * pitch..(row + 1) * pitch].swap_with_slice(&mut lower[..pitch]);
        }
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    crate::core::hires_publish(width, height, |out| out.copy_from_slice(&pixels));
    if fits {
        // The freshly read buffer is tightly packed and bounds were checked above.
        unsafe { video_fit(h, PixelFormat::Xrgb8888, pixels.as_ptr(), width as usize, rows, pitch) };
    }
    if let Some(video) = &mut h.hardware {
        video.pixels = pixels;
    }
}

/// The size a picture of this shape takes in the 240x160 buffer.
fn fitted_size(aspect: f32) -> (usize, usize) {
    let (dw, dh) = (GBA_W as usize, GBA_H as usize);
    let aspect = if (1.2..=2.0).contains(&aspect) {
        aspect
    } else {
        4.0 / 3.0
    };
    if aspect >= dw as f32 / dh as f32 {
        (dw, ((dw as f32 / aspect) as usize).clamp(1, dh))
    } else {
        (((dh as f32 * aspect) as usize).clamp(1, dw), dh)
    }
}

/// Fits a frame larger than the 240x160 buffer (a home console's) into it at its shape,
/// averaging the source pixels that land on each output pixel, with black bars either side.
unsafe fn video_fit(h: &mut Host, format: PixelFormat, data: *const u8, width: usize, height: usize, pitch: usize) {
    let (dw, dh) = (GBA_W as usize, GBA_H as usize);
    let (ow, oh) = fitted_size(h.aspect);
    let (ox, oy) = ((dw - ow) / 2, (dh - oh) / 2);
    h.video.fill(0);
    if width == 0 || height == 0 {
        return;
    }
    for y in 0..oh {
        let y0 = y * height / oh;
        let y1 = ((y + 1) * height).div_ceil(oh).clamp(y0 + 1, height);
        for x in 0..ow {
            let x0 = x * width / ow;
            let x1 = ((x + 1) * width).div_ceil(ow).clamp(x0 + 1, width);
            let (mut b, mut g, mut r) = (0u32, 0u32, 0u32);
            for sy in y0..y1 {
                let row = data.add(sy * pitch);
                for sx in x0..x1 {
                    let (pb, pg, pr) = match format {
                        PixelFormat::Xrgb8888 => {
                            let p = ptr::read_unaligned((row as *const u32).add(sx));
                            (p & 0xff, (p >> 8) & 0xff, (p >> 16) & 0xff)
                        }
                        PixelFormat::Rgb565 => {
                            let p = ptr::read_unaligned((row as *const u16).add(sx)) as u32;
                            let (r5, g6, b5) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
                            ((b5 << 3) | (b5 >> 2), (g6 << 2) | (g6 >> 4), (r5 << 3) | (r5 >> 2))
                        }
                    };
                    b += pb;
                    g += pg;
                    r += pr;
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = ((y + oy) * dw + ox + x) * 4;
            h.video[o] = (b / n) as u8;
            h.video[o + 1] = (g / n) as u8;
            h.video[o + 2] = (r / n) as u8;
            h.video[o + 3] = 0;
        }
    }
}

unsafe extern "C" fn audio_sample(left: i16, right: i16) {
    with_host(|h| h.audio.extend_from_slice(&[left, right]));
}

unsafe extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    if !data.is_null() {
        with_host(|h| {
            h.audio
                .extend_from_slice(std::slice::from_raw_parts(data, frames * 2))
        });
    }
    frames
}

unsafe extern "C" fn input_poll() {}

/// RETRO_DEVICE_POINTER and its ids: x, y, pressed.
const DEVICE_POINTER: c_uint = 6;
const POINTER_X: c_uint = 0;
const POINTER_Y: c_uint = 1;
const POINTER_PRESSED: c_uint = 2;

/// The touch point as libretro's pointer: -0x7fff..0x7fff across the whole frame, the touch
/// screen being its bottom half (a DS core's screens stacked top and bottom).
fn pointer(h: &Host, index: c_uint, id: c_uint) -> i16 {
    let (Some((w, ht)), Some((x, y)), 0) = (h.native, h.touch, index) else {
        return 0;
    };
    let along = |at: u32, size: u32| ((2 * at as i64 + 1) * 0x7fff / size.max(1) as i64 - 0x7fff) as i16;
    match id {
        POINTER_X => along((x as u32).min(w.saturating_sub(1)), w),
        POINTER_Y => along((ht / 2 + y as u32).min(ht.saturating_sub(1)), ht),
        POINTER_PRESSED => 1,
        _ => 0,
    }
}

unsafe extern "C" fn input_state(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
    let device = device & DEVICE_MASK;
    if device == DEVICE_POINTER {
        if port != 0 {
            return 0;
        }
        return with_host(|h| pointer(h, index, id)).unwrap_or(0);
    }
    if device == DEVICE_ANALOG {
        if port != 0 || index > 1 || id > 1 {
            return 0;
        }
        return with_host(|h| h.sticks[(index * 2 + id) as usize]).unwrap_or(0);
    }
    if device != DEVICE_JOYPAD {
        return 0;
    }
    with_host(|h| {
        let Some(&input) = h.inputs.get(port as usize) else {
            return 0;
        };
        match id {
            JOYPAD_MASK => input as i16,
            _ if id < 16 => ((input >> id) & 1) as i16,
            _ => 0,
        }
    })
    .unwrap_or(0)
}

/// FinalBurn Neo's cheats are core options named so, one per cheat.
pub const OPTION_CHEAT_PREFIX: &str = "fbneo-cheat-";
/// A cheat code that sets a core option: "option:<key>=<value>".
pub const OPTION_CHEAT: &str = "option:";

/// "[Cheat][mslug] Infinite Lives" -> "Infinite Lives".
fn option_cheat_name(desc: &str) -> String {
    let mut rest = desc.trim();
    while let Some(after) = rest.strip_prefix('[').and_then(|r| r.split_once(']')).map(|(_, a)| a) {
        rest = after.trim_start();
    }
    match rest.is_empty() {
        true => desc.trim().to_owned(),
        false => rest.to_owned(),
    }
}

/// "fbneo-cheat-12-mslug-..." -> 12.
fn option_cheat_number(key: &str) -> u32 {
    key.strip_prefix(OPTION_CHEAT_PREFIX)
        .and_then(|rest| rest.split('-').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(u32::MAX)
}

pub struct LibretroCore {
    api: Api,
    host: Box<Host>,
    rom: Vec<u8>,
    rom_path: Option<CString>,
    av: AvInfo,
    loaded: bool,
    state_size: Option<(usize, usize)>,
    takes_xy: bool,
    keeps_states: bool,
    port_device: c_uint,
    second_pad: bool,
    /// What it holds down, for the frames run without a link.
    second: ButtonMask,
    lib: std::mem::ManuallyDrop<Library>,
    /// PPSSPP leaves thread-exit hooks pointing into its library, so unmapping it makes the
    /// thread that ran it crash when that thread ends. It stays mapped after its last use, and
    /// the next open of it finds it already there.
    keep_mapped: bool,
    /// Where the core keeps the game's save, when that is a file and not its save RAM.
    card: Option<CardFile>,
}

/// Disc images and arcade archives are opened by the core, which may also need adjacent files.
fn content_needs_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
        ["cue", "chd", "m3u", "pbp", "iso", "cso", "zip"]
            .iter()
            .any(|d| ext.eq_ignore_ascii_case(d))
    })
}

/// Says on stderr when the core never declared `key`, or declared it without `value`, and
/// returns whether it did.
fn warn_undeclared(
    declared: &std::collections::HashMap<String, Vec<String>>,
    key: &str,
    value: &str,
) -> bool {
    if declared.is_empty() {
        return false;
    }
    match declared.get(key) {
        None => eprintln!("slot-retro: core declares no option {key:?}, setting it anyway"),
        Some(values) if !values.is_empty() && !values.iter().any(|v| v == value) => {
            eprintln!("slot-retro: core declares {key:?} as {values:?}, not {value:?}")
        }
        Some(_) => return false,
    }
    true
}

/// The most declared keys named in the open log line.
const DECLARED_LOG_MAX: usize = 256;

/// Logs, at each SET_VARIABLES declaration (in init or in load_game), the keys the core
/// declared, then checks the options set so far (the preset first) against them. Returns how
/// many options it warned about.
fn log_declared(
    declared: &std::collections::HashMap<String, Vec<String>>,
    options: &std::collections::HashMap<String, CString>,
) -> usize {
    let mut keys: Vec<&str> = declared.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let more = keys.len().saturating_sub(DECLARED_LOG_MAX);
    keys.truncate(DECLARED_LOG_MAX);
    eprintln!(
        "slot-retro: core declares {} options {keys:?}{}",
        keys.len() + more,
        if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        }
    );
    let mut set: Vec<(&str, &str)> = options
        .iter()
        .filter_map(|(k, v)| Some((k.as_str(), v.to_str().ok()?)))
        .collect();
    set.sort_unstable();
    set.into_iter()
        .filter(|(key, value)| warn_undeclared(declared, key, value))
        .count()
}

fn cdir(path: &Path) -> Result<CString, CoreError> {
    CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| CoreError::Load(format!("{} contains a nul", path.display())))
}

impl LibretroCore {
    pub fn open(dylib: &Path) -> Result<Self, CoreError> {
        let dir = dylib.parent().unwrap_or(Path::new(".")).to_path_buf();
        Self::open_with(dylib, &dir, &dir)
    }

    pub fn open_with(dylib: &Path, system_dir: &Path, save_dir: &Path) -> Result<Self, CoreError> {
        Self::open_preset(dylib, system_dir, save_dir, &[])
    }

    pub fn open_preset(
        dylib: &Path,
        system_dir: &Path,
        save_dir: &Path,
        preset: &[(&str, &str)],
    ) -> Result<Self, CoreError> {
        Self::open_configured(dylib, system_dir, save_dir, preset, None)
    }

    /// Enables GLES 3 negotiation for a core with a full-path content API.
    pub fn open_with_hardware(
        dylib: &Path,
        system_dir: &Path,
        save_dir: &Path,
        preset: &[(&str, &str)],
        target: Box<dyn HardwareTarget>,
    ) -> Result<Self, CoreError> {
        Self::open_configured(dylib, system_dir, save_dir, preset, Some(HardwareVideo::new(target)))
    }

    fn open_configured(
        dylib: &Path,
        system_dir: &Path,
        save_dir: &Path,
        preset: &[(&str, &str)],
        hardware: Option<HardwareVideo>,
    ) -> Result<Self, CoreError> {
        if LIVE.swap(true, Ordering::SeqCst) {
            return Err(CoreError::Unsupported("a core is already open".into()));
        }
        Self::open_inner(dylib, system_dir, save_dir, preset, hardware)
            .inspect_err(|_| LIVE.store(false, Ordering::SeqCst))
    }

    /// The core keeps its memory cards as files in `folder`, one folder a game: the card there is
    /// the game's save. The folder is emptied as a game loads, so it holds nothing else.
    pub fn set_card_folder(&mut self, folder: PathBuf) {
        self.card = Some(CardFile::new(folder));
    }

    pub fn reported_system_dir(&self) -> String {
        self.host.system_dir.to_string_lossy().into_owned()
    }

    pub fn reported_save_dir(&self) -> String {
        self.host.save_dir.to_string_lossy().into_owned()
    }

    pub fn asked_for_rumble(&self) -> bool {
        self.host.asked_for_rumble
    }

    pub fn set_option(&mut self, key: &str, value: &str) {
        warn_undeclared(&self.host.declared, key, value);
        let Ok(value) = CString::new(value) else {
            return;
        };
        self.host.options.insert(key.to_string(), value);
        self.host.options_dirty = true;
    }

    pub fn options(&self) -> Vec<(String, String)> {
        self.host
            .options
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.to_str().ok()?.to_string())))
            .collect()
    }

    pub fn declared_options(&self) -> &std::collections::HashMap<String, Vec<String>> {
        &self.host.declared
    }

    pub fn option(&self, key: &str) -> Option<String> {
        self.host
            .options
            .get(key)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
    }

    fn open_inner(
        dylib: &Path,
        system_dir: &Path,
        save_dir: &Path,
        preset: &[(&str, &str)],
        hardware: Option<HardwareVideo>,
    ) -> Result<Self, CoreError> {
        let lib = unsafe { Library::new(dylib) }.map_err(|e| CoreError::Load(e.to_string()))?;
        let api = unsafe { Api::load(&lib) }?;
        let version = unsafe { (api.api_version)() };
        if version != API_VERSION {
            return Err(CoreError::Unsupported(format!("libretro api {version}")));
        }
        let mut host = Box::new(Host {
            video: vec![0; VIDEO_BYTES],
            format: PixelFormat::Xrgb8888,
            hardware,
            audio: Vec::new(),
            inputs: [0; 2],
            system_dir: cdir(system_dir)?,
            save_dir: cdir(save_dir)?,
            rumble: Rumble::default(),
            asked_for_rumble: false,
            closed_itself: false,
            aspect: 4.0 / 3.0,
            fit_tick: 0,
            skipping: false,
            answers_av: false,
            whole_frames: false,
            disk: None,
            sticks: [0; 4],
            netpacket: None,
            net: Link::default(),
            net_peer: None,
            audio_status: None,
            options: preset
                .iter()
                .filter_map(|(k, v)| Some((k.to_string(), CString::new(*v).ok()?)))
                .collect(),
            options_dirty: false,
            declared: std::collections::HashMap::new(),
            memory: Vec::new(),
            declared_desc: std::collections::HashMap::new(),
            declared_default: std::collections::HashMap::new(),
            native: None,
            touch: None,
        });
        unsafe {
            let _a = Active::bind(&mut host);
            (api.set_environment)(environment);
            (api.set_video_refresh)(video_refresh);
            (api.set_audio_sample)(audio_sample);
            (api.set_audio_sample_batch)(audio_batch);
            (api.set_input_poll)(input_poll);
            (api.set_input_state)(input_state);
            (api.init)();
        }
        Ok(LibretroCore {
            api,
            host,
            rom: Vec::new(),
            rom_path: None,
            av: AvInfo {
                fps: 0.0,
                sample_rate: 0.0,
            },
            loaded: false,
            state_size: None,
            takes_xy: false,
            keeps_states: true,
            port_device: DEVICE_JOYPAD,
            second_pad: false,
            second: ButtonMask::default(),
            lib: std::mem::ManuallyDrop::new(lib),
            card: None,
            keep_mapped: dylib
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().starts_with("ppsspp")),
        })
    }

    fn unload(&mut self) {
        if !self.loaded {
            return;
        }
        let current = self.bind_render_target();
        let destroy = current.then_some(self.host.hardware.as_ref())
            .flatten().and_then(|v| v.callback).and_then(|v| v.context_destroy);
        {
            let _a = Active::bind(&mut self.host);
            unsafe {
                if let Some(destroy) = destroy {
                    destroy();
                }
                (self.api.unload_game)();
            }
        }
        if let Some(video) = &mut self.host.hardware {
            video.stop();
        }
        // The descriptors point into the game's memory: never read them past its unload.
        self.host.memory.clear();
        self.host.closed_itself = false;
        self.loaded = false;
        crate::core::hires_clear();
    }

    fn start_render_target(&mut self, av: &SystemAvInfo) -> Result<(), CoreError> {
        let Some(video) = &mut self.host.hardware else { return Ok(()); };
        let Some(request) = video.callback else {
            return Err(CoreError::Unsupported("core did not request GLES 3".into()));
        };
        let size = framebuffer_size(&av.geometry);
        if !HardwareVideo::fits(size) {
            return Err(CoreError::Unsupported(format!("hardware framebuffer {}x{}", size.0, size.1)));
        }
        video.target.start(size, request.depth, request.depth && request.stencil)?;
        video.target.make_current()?;
        video.ready = true;
        video.size = size;
        video.timing = (av.timing.fps, av.timing.sample_rate);
        if let Some(reset) = request.context_reset {
            let _a = Active::bind(&mut self.host);
            unsafe { reset() };
        }
        self.release_render_target();
        Ok(())
    }

    fn bind_render_target(&mut self) -> bool {
        self.host.hardware.as_mut().is_none_or(|video| video.bind())
    }

    fn release_render_target(&mut self) {
        if let Some(video) = self.host.hardware.as_mut().filter(|v| v.ready) {
            video.target.release_current();
        }
    }

    /// A home console core takes X and Y as its own buttons instead of turbo A and B.
    /// Answers the core's question whether a frame will be seen, so it can skip drawing the
    /// frames fast forward runs past.
    pub fn set_answers_av(&mut self, on: bool) {
        self.host.answers_av = on;
    }

    /// A console core whose pictures can be smaller than 240x160 (Genesis Plus GX's Game Gear)
    /// still has them drawn by the video pass, scaled as a console's.
    pub fn set_whole_frames(&mut self, on: bool) {
        self.host.whole_frames = on;
    }

    /// The pad the core is told is plugged into port 1, before the game loads: a DualShock for
    /// the PlayStation, so games that read the sticks find them.
    pub fn set_port_device(&mut self, device: c_uint) {
        self.port_device = device;
    }

    /// Plugs a pad into port 2 as the game loads, for a game two consoles play together.
    pub fn plug_second_pad(&mut self) {
        self.second_pad = true;
    }

    /// For a core that says it has states and puts no game in progress in them: it gives none and
    /// takes none.
    pub fn set_keeps_states(&mut self, on: bool) {
        self.keeps_states = on;
    }

    pub fn set_takes_xy(&mut self, on: bool) {
        self.takes_xy = on;
    }

    /// Keeps every frame whole at this size (a DS core's 256x384), before the game loads:
    /// what `video_size` and `video_xrgb8888` then give, and what the pointer spans.
    pub fn set_native_video(&mut self, width: u32, height: u32) {
        self.host.native = Some((width, height));
        self.host.video = vec![0; (width * height * 4) as usize];
    }

    fn serialize_at(&mut self, size: usize) -> Option<Vec<u8>> {
        if !self.bind_render_target() {
            return None;
        }
        let mut buf = vec![0u8; size];
        let ok = {
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.serialize)(buf.as_mut_ptr() as *mut c_void, size) }
        };
        self.release_render_target();
        ok.then_some(buf)
    }

    fn memory(&self, id: c_uint) -> Option<&[u8]> {
        let data = unsafe { (self.api.get_memory_data)(id) };
        let len = unsafe { (self.api.get_memory_size)(id) };
        if data.is_null() || len == 0 {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(data as *const u8, len) })
    }

    fn memory_mut(&mut self, id: c_uint) -> Option<&mut [u8]> {
        let data = unsafe { (self.api.get_memory_data)(id) };
        let len = unsafe { (self.api.get_memory_size)(id) };
        if data.is_null() || len == 0 {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts_mut(data as *mut u8, len) })
    }
}

impl Drop for LibretroCore {
    fn drop(&mut self) {
        self.unload();
        unsafe {
            let _a = Active::bind(&mut self.host);
            (self.api.deinit)();
        }
        LIVE.store(false, Ordering::SeqCst);
        if !self.keep_mapped {
            // SAFETY: the core was deinitialised above and nothing calls into it again.
            unsafe { std::mem::ManuallyDrop::drop(&mut self.lib) };
        }
    }
}

// rcheevos' GBA address space is IWRAM, EWRAM, SRAM in that order. A core may describe a region
// in several windows (gpSP: EWRAM as eight 32 KiB ones), so only the contiguous prefix of each
// region is copied, and the evaluator rejects reads past it instead of reading stale RAM.
fn copy_gba_achievement_map(descriptors: &[MemoryDescriptor], ram: &mut [u8]) -> [usize; 3] {
    if ram.len() < 0x58000 {
        return [0; 3];
    }
    let mut valid = [0; 3];
    for (region, (start, destination, size)) in [
        (0x0300_0000usize, 0usize, 0x8000usize),
        (0x0200_0000, 0x8000, 0x40000),
        (0x0e00_0000, 0x48000, 0x10000),
    ]
    .into_iter()
    .enumerate()
    {
        let mut copied = 0usize;
        while copied < size {
            let address = start + copied;
            let Some(desc) = descriptors.iter().find(|desc| {
                !desc.ptr.is_null()
                    && desc.disconnect == 0
                    && desc.start <= address
                    && desc
                        .start
                        .checked_add(desc.len)
                        .is_some_and(|end| address < end)
            }) else {
                break;
            };
            let delta = address - desc.start;
            let bytes = (desc.len - delta).min(size - copied);
            let Some(source) = desc.offset.checked_add(delta) else {
                break;
            };
            if source
                .checked_add(bytes)
                .is_none_or(|end| end > isize::MAX as usize)
            {
                break;
            }
            // SAFETY: the descriptor is the loaded core's own, bounded by its declared length.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    (desc.ptr as *const u8).add(source),
                    ram[destination + copied..].as_mut_ptr(),
                    bytes,
                );
            }
            copied += bytes;
        }
        valid[region] = copied;
    }
    valid
}

/// The Game Boy's descriptors use its CPU addresses: ROM 0000-7fff, VRAM 8000-9fff, cart RAM
/// a000-bfff, WRAM c000-dfff, IO and HRAM ff00-ffff, and the Color's extra WRAM banks from
/// 10000. Unmapped windows stay uncovered.
fn copy_gb_achievement_map(
    descriptors: &[MemoryDescriptor],
    ram: &mut [u8],
    coverage: &mut [u8],
) -> usize {
    const LIMIT: usize = 0x17000;
    if ram.len() < LIMIT || coverage.len() < LIMIT {
        return 0;
    }
    coverage[..LIMIT].fill(0);
    let mut filled = 0usize;
    for desc in descriptors {
        if desc.ptr.is_null() || desc.disconnect != 0 {
            continue;
        }
        let start = desc.start;
        if start >= LIMIT {
            continue;
        }
        let len = desc.len.min(LIMIT - start);
        if len == 0 {
            continue;
        }
        if desc
            .offset
            .checked_add(len)
            .is_none_or(|end| end > isize::MAX as usize)
        {
            continue;
        }
        // SAFETY: as above, a span of the core's own declared window.
        unsafe {
            std::ptr::copy_nonoverlapping(
                (desc.ptr as *const u8).add(desc.offset),
                ram[start..start + len].as_mut_ptr(),
                len,
            );
        }
        for flag in &mut coverage[start..start + len] {
            if *flag == 0 {
                filled += 1;
            }
            *flag = 1;
        }
    }
    filled
}

/// Where RetroAchievements reads a home console (rcheevos console maps): its work RAM from 0,
/// mirrored up to `mirror_to`, and the cart's battery RAM at `save_at`.
struct HomeMap {
    ram: usize,
    mirror_to: usize,
    save_at: usize,
    save_max: usize,
    /// The work RAM's address on the console bus, for cores that only describe it in a map.
    bus: usize,
    /// RetroAchievements reads this RAM in 16-bit words of the host's byte order (Arcade, as
    /// FinalBurn Neo keeps it); a core that flags its RAM big-endian has each word swapped.
    host_words: bool,
}

/// libretro.h: RETRO_MEMDESC_BIGENDIAN.
const MEMDESC_BIGENDIAN: u64 = 1 << 1;

fn home_map(console: u32) -> Option<HomeMap> {
    let map = |ram, mirror_to, save_at, save_max, bus, host_words| HomeMap {
        ram,
        mirror_to,
        save_at,
        save_max,
        bus,
        host_words,
    };
    match console {
        // NES: 2 KiB mirrored up to 0x2000, cart RAM at 0x6000.
        7 => Some(map(0x800, 0x2000, 0x6000, 0x2000, 0, false)),
        // Super Nintendo: 128 KiB WRAM, cart RAM after it.
        3 => Some(map(0x20000, 0x20000, 0x20000, 0x20000, 0x7e_0000, false)),
        // Mega Drive: 64 KiB 68000 RAM, cart RAM after it.
        1 => Some(map(0x10000, 0x10000, 0x10000, 0x10000, 0xff_0000, false)),
        // Master System and Game Gear: 8 KiB RAM, 32 KiB of cart RAM after it.
        11 | 15 => Some(map(0x2000, 0x2000, 0x2000, 0x8000, 0xc000, false)),
        // Arcade (a Neo Geo set on FinalBurn Neo): its 64 KiB 68000 RAM.
        27 => Some(map(0x10000, 0x10000, 0x10000, 0, 0, true)),
        _ => None,
    }
}

/// Copies `len` bytes to `at`, marking them mapped. Returns how many bytes were newly covered.
fn cover(src: *const u8, len: usize, at: usize, ram: &mut [u8], coverage: &mut [u8]) -> usize {
    let end = (at + len).min(ram.len()).min(coverage.len());
    if src.is_null() || end <= at {
        return 0;
    }
    // SAFETY: `src` is a core memory region of at least `len` bytes.
    unsafe { std::ptr::copy_nonoverlapping(src, ram[at..end].as_mut_ptr(), end - at) };
    let mut filled = 0;
    for flag in &mut coverage[at..end] {
        if *flag == 0 {
            filled += 1;
        }
        *flag = 1;
    }
    filled
}

impl LibretroCore {
    fn copy_home_achievement_map(
        &self,
        map: &HomeMap,
        ram: &mut [u8],
        coverage: &mut [u8],
    ) -> usize {
        let limit = map.save_at + map.save_max;
        if ram.len() < limit || coverage.len() < limit {
            return 0;
        }
        coverage[..limit].fill(0);
        let mut source = unsafe { (self.api.get_memory_data)(MEMORY_SYSTEM_RAM) } as *const u8;
        let mut size = unsafe { (self.api.get_memory_size)(MEMORY_SYSTEM_RAM) };
        if source.is_null() || size == 0 {
            // bsnes and others may describe the work RAM only in a memory map.
            if let Some(desc) = self
                .host
                .memory
                .iter()
                .find(|d| !d.ptr.is_null() && d.start == map.bus && d.len >= map.ram)
            {
                source = unsafe { (desc.ptr as *const u8).add(desc.offset) };
                size = map.ram;
            }
        }
        if source.is_null() || size == 0 {
            return 0;
        }
        let size = size.min(map.ram);
        let mut filled = 0;
        let mut at = 0;
        while at < map.mirror_to {
            filled += cover(source, size, at, ram, coverage);
            at += map.ram;
        }
        let big = self.host.memory.iter().any(|d| {
            d.flags & MEMDESC_BIGENDIAN != 0
                && !d.ptr.is_null()
                && unsafe { (d.ptr as *const u8).add(d.offset) } == source
        });
        if map.host_words && big {
            let end = map.mirror_to.min(ram.len());
            for pair in ram[..end].chunks_exact_mut(2) {
                pair.swap(0, 1);
            }
        }
        let save = unsafe { (self.api.get_memory_data)(MEMORY_SAVE_RAM) } as *const u8;
        let save_size = unsafe { (self.api.get_memory_size)(MEMORY_SAVE_RAM) }.min(map.save_max);
        if save_size > 0 {
            filled += cover(save, save_size, map.save_at, ram, coverage);
        }
        filled
    }
}

/// PlayStation (rcheevos console 12): 2 MiB of RAM from 0, then the 1 KiB scratchpad, which
/// PCSX-ReARMed describes only in its memory map.
const PS1: u32 = 12;
const PS1_RAM: usize = 0x20_0000;
const PS1_SCRATCHPAD: usize = 0x400;
const PS1_SCRATCHPAD_BUS: usize = 0x1f80_0000;

impl RetroCore for LibretroCore {
    fn work_ram(&self) -> Option<&[u8]> {
        self.memory(MEMORY_SYSTEM_RAM).filter(|_| self.loaded)
    }

    fn achievement_regions(&self, console: u32) -> [(u32, &[u8]); 2] {
        let empty: [(u32, &[u8]); 2] = [(0, &[]), (0, &[])];
        if !self.loaded {
            return empty;
        }
        if console != PS1 {
            let size = match console {
                18 => 0x40_0000, // melonDS main RAM
                40 => 0x100_0000, // Nodosumi system RAM
                41 => 0x200_0000, // PPSSPP, from 0x08000000: a PSP-1000's
                _ => return empty,
            };
            let ram = self.memory(MEMORY_SYSTEM_RAM)
                .and_then(|mem| mem.get(..size))
                .unwrap_or_default();
            // The currently shipped melonDS exports only main RAM. An absent DTCM
            // stays unmapped rather than reading another region as achievement data.
            return [(0, ram), (0, &[])];
        }
        let mut regions: [(u32, &[u8]); 2] = [(0, &[]), (PS1_RAM as u32, &[])];
        let ram = unsafe { (self.api.get_memory_data)(MEMORY_SYSTEM_RAM) } as *const u8;
        let size = unsafe { (self.api.get_memory_size)(MEMORY_SYSTEM_RAM) };
        if !ram.is_null() && size >= PS1_RAM {
            // SAFETY: the core's own RAM, that long, which it writes only while it runs a
            // frame: that takes `&mut self`.
            regions[0].1 = unsafe { std::slice::from_raw_parts(ram, PS1_RAM) };
        }
        let scratchpad = self.host.memory.iter().find(|d| {
            !d.ptr.is_null() && d.start == PS1_SCRATCHPAD_BUS && d.len >= PS1_SCRATCHPAD
        });
        if let Some(desc) = scratchpad {
            // SAFETY: as above, for the part of memory the core described.
            regions[1].1 = unsafe {
                std::slice::from_raw_parts((desc.ptr as *const u8).add(desc.offset), PS1_SCRATCHPAD)
            };
        }
        regions
    }

    fn achievement_memory_for_console(
        &self,
        ram: &mut [u8],
        coverage: &mut [u8],
        console: u32,
    ) -> [usize; 3] {
        if !self.loaded {
            return [0; 3];
        }
        if console == 4 || console == 6 {
            let filled = copy_gb_achievement_map(&self.host.memory, ram, coverage);
            // A mapped WRAM window is required, not merely ROM or VRAM.
            return [
                if filled > 0 && coverage.get(0xc000) == Some(&1) {
                    filled
                } else {
                    0
                },
                0,
                0,
            ];
        }
        if let Some(map) = home_map(console) {
            // Valid only with the work RAM itself mapped at address 0.
            let filled = self.copy_home_achievement_map(&map, ram, coverage);
            return [
                if coverage.first() == Some(&1) {
                    filled
                } else {
                    0
                },
                0,
                0,
            ];
        }
        self.achievement_memory(ram)
    }

    fn achievement_memory(&self, ram: &mut [u8]) -> [usize; 3] {
        if ram.len() < 0x58000 || !self.loaded {
            return [0; 3];
        }
        let mut valid = copy_gba_achievement_map(&self.host.memory, ram);
        // Some cores expose save memory only as RETRO_MEMORY_SAVE_RAM.
        if valid[2] < 0x10000 {
            let source = unsafe { (self.api.get_memory_data)(MEMORY_SAVE_RAM) };
            let bytes = unsafe { (self.api.get_memory_size)(MEMORY_SAVE_RAM) }.min(0x10000);
            if !source.is_null() && bytes > valid[2] {
                // SAFETY: the core's save RAM, at least `bytes` long.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        source as *const u8,
                        ram[0x48000..].as_mut_ptr(),
                        bytes,
                    );
                }
                valid[2] = bytes;
            }
        }
        valid
    }

    fn set_option(&mut self, key: &str, value: &str) {
        LibretroCore::set_option(self, key, value);
    }

    fn takes_xy(&self) -> bool {
        self.takes_xy
    }

    fn video_size(&self) -> (u32, u32) {
        self.host.native.unwrap_or((GBA_W, GBA_H))
    }

    fn set_touch(&mut self, at: Option<(u8, u8)>) {
        self.host.touch = at;
    }

    // `set_lid` stays the trait's default (ignored). melonDS 0.9.3 declares no lid option and
    // only a "Close lid" joypad input; which button it reads and whether a press holds or
    // toggles the lid is not known here, so the console's lid is not passed on to it.

    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.unload();
        self.state_size = None;
        crate::core::hires_clear();
        if let Some(card) = &mut self.card {
            card.start(rom)?;
        }
        let by_path = self.host.hardware.is_some() || content_needs_path(rom);
        self.rom = if by_path {
            Vec::new()
        } else {
            std::fs::read(rom)?
        };
        self.rom_path = Some(
            CString::new(rom.as_os_str().as_encoded_bytes())
                .map_err(|_| CoreError::Load("rom path contains a nul".into()))?,
        );
        let info = GameInfo {
            path: self.rom_path.as_ref().map_or(ptr::null(), |p| p.as_ptr()),
            data: if by_path {
                ptr::null()
            } else {
                self.rom.as_ptr() as *const c_void
            },
            size: if by_path { 0 } else { self.rom.len() },
            meta: ptr::null(),
        };
        let ok = {
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.load_game)(&info) }
        };
        if !ok {
            if let Some(video) = &mut self.host.hardware {
                video.stop();
            }
            self.rom = Vec::new();
            self.rom_path = None;
            return Err(CoreError::Load(format!("core refused {}", rom.display())));
        }
        self.loaded = true;
        let mut av = SystemAvInfo::default();
        unsafe { (self.api.get_system_av_info)(&mut av) };
        if let Err(error) = self.start_render_target(&av) {
            self.unload();
            self.rom_path = None;
            return Err(error);
        }
        self.av = AvInfo {
            fps: av.timing.fps,
            sample_rate: av.timing.sample_rate,
        };
        self.host.aspect = av.geometry.aspect_ratio;
        unsafe { (self.api.set_controller_port_device)(0, self.port_device) };
        if self.second_pad {
            unsafe { (self.api.set_controller_port_device)(1, DEVICE_JOYPAD) };
        }
        Ok(())
    }

    fn run_frame(&mut self, input: ButtonMask) {
        self.run_frame_linked(input, self.second);
    }

    fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
        self.second = pad.unwrap_or_default();
        if pad.is_some() && self.loaded && !self.second_pad {
            self.second_pad = true;
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.set_controller_port_device)(1, DEVICE_JOYPAD) };
        }
    }

    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        if !self.loaded || !self.bind_render_target() {
            return;
        }
        self.host.inputs = [p1.0, p2.0];
        {
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.run)() };
        }
        self.release_render_target();
    }

    fn reset(&mut self) {
        if !self.loaded || !self.bind_render_target() {
            return;
        }
        {
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.reset)() };
        }
        self.release_render_target();
    }

    fn set_frame_skip(&mut self, skip: bool) {
        self.host.skipping = skip;
        let _a = Active::bind(&mut self.host);
        unsafe { report_audio_status(skip) };
    }

    fn video_xrgb8888(&self) -> &[u8] {
        &self.host.video
    }

    fn set_sticks(&mut self, sticks: [i16; 4]) {
        self.host.sticks = sticks;
    }

    fn discs(&self) -> Option<(u32, u32)> {
        let disk = self.host.disk?;
        let (index, count) = (disk.get_image_index?, disk.get_num_images?);
        let (at, of) = unsafe { (index(), count()) };
        (of > 1).then_some((at.min(of - 1), of))
    }

    fn set_disc(&mut self, at: u32) -> bool {
        let Some(disk) = self.host.disk else {
            return false;
        };
        let (Some(eject), Some(set)) = (disk.set_eject_state, disk.set_image_index) else {
            return false;
        };
        if !self.bind_render_target() {
            return false;
        }
        let changed = {
            let _a = Active::bind(&mut self.host);
            // As a player would: open the lid, change the disc, close it.
            unsafe { eject(true) && set(at) && eject(false) }
        };
        self.release_render_target();
        changed
    }

    fn option_cheats(&self) -> Vec<(String, String, Vec<String>)> {
        let mut cheats: Vec<(String, String, Vec<String>)> = self
            .host
            .declared
            .iter()
            .filter(|(key, values)| key.starts_with(OPTION_CHEAT_PREFIX) && values.len() > 1)
            .map(|(key, values)| {
                let desc = self.host.declared_desc.get(key).map(String::as_str).unwrap_or(key);
                (key.clone(), option_cheat_name(desc), values.clone())
            })
            .collect();
        // In the file's order: the key carries the cheat's number.
        cheats.sort_by_key(|(key, _, _)| option_cheat_number(key));
        cheats
    }

    fn set_cheats(&mut self, codes: &[String]) {
        if !self.loaded {
            return;
        }
        // A core whose cheats are its own options (FinalBurn Neo): every one back to its
        // default, then those turned on to their value.
        let option_keys: Vec<String> = self
            .host
            .declared
            .keys()
            .filter(|key| key.starts_with(OPTION_CHEAT_PREFIX))
            .cloned()
            .collect();
        for key in &option_keys {
            if let Some(off) = self.host.declared.get(key).and_then(|v| v.first()).cloned() {
                self.set_option(key, &off);
            }
        }
        for code in codes {
            if let Some((key, value)) = code.strip_prefix(OPTION_CHEAT).and_then(|r| r.split_once('=')) {
                if option_keys.iter().any(|k| k == key) {
                    self.set_option(key, value);
                }
            }
        }
        let codes: Vec<&String> = codes.iter().filter(|c| !c.starts_with(OPTION_CHEAT)).collect();
        if !self.bind_render_target() {
            return;
        }
        {
            let _a = Active::bind(&mut self.host);
            if let Some(reset) = self.api.cheat_reset {
                unsafe { reset() };
            }
            if let Some(set) = self.api.cheat_set {
                for (at, code) in codes.iter().enumerate() {
                    let Ok(code) = std::ffi::CString::new(code.as_str()) else {
                        continue;
                    };
                    unsafe { set(at as c_uint, true, code.as_ptr()) };
                }
            }
        }
        self.release_render_target();
    }

    fn take_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.host.audio)
    }

    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        if !self.keeps_states {
            return Err(CoreError::State("this core keeps no state".into()));
        }
        let chip = unsafe { (self.api.get_memory_size)(MEMORY_SAVE_RAM) };
        if let Some(buf) = self
            .state_size
            .filter(|&(_, at)| at == chip)
            .and_then(|(size, _)| self.serialize_at(size))
        {
            return Ok(buf);
        }
        if !self.bind_render_target() {
            return Err(CoreError::State("no graphics context".into()));
        }
        let size = unsafe { (self.api.serialize_size)() };
        self.release_render_target();
        self.state_size = (size > 0).then_some((size, chip));
        if size == 0 {
            return Err(CoreError::State("core reports no state".into()));
        }
        self.serialize_at(size)
            .ok_or_else(|| CoreError::State("serialize refused".into()))
    }

    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        if data.is_empty() {
            return Err(CoreError::State("empty state".into()));
        }
        if !self.keeps_states {
            return Err(CoreError::State("this core keeps no state".into()));
        }
        if !self.bind_render_target() {
            return Err(CoreError::State("no graphics context".into()));
        }
        let ok = {
            let _a = Active::bind(&mut self.host);
            unsafe { (self.api.unserialize)(data.as_ptr() as *const c_void, data.len()) }
        };
        self.release_render_target();
        if ok {
            Ok(())
        } else {
            Err(CoreError::State("unserialize refused".into()))
        }
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        if let Some(card) = &self.card {
            return card.read();
        }
        let mut sav = self.memory(MEMORY_SAVE_RAM)?.to_vec();
        if let Some(rtc) = self.memory(MEMORY_RTC) {
            sav.extend_from_slice(rtc);
        }
        Some(sav)
    }

    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        if let Some(card) = &mut self.card {
            return Ok(card.write(data)?);
        }
        let Some(ram) = self.memory_mut(MEMORY_SAVE_RAM) else {
            return Err(CoreError::Unsupported("core exposes no save ram".into()));
        };
        let n = ram.len().min(data.len());
        ram[..n].copy_from_slice(&data[..n]);
        let rest = &data[n..];
        if let Some(rtc) = self.memory_mut(MEMORY_RTC) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let converted = (rest.len() != rtc.len())
                .then(|| crate::rtc::convert(rest, rtc.len(), now))
                .flatten();
            let rest = converted.as_deref().unwrap_or(rest);
            let m = rtc.len().min(rest.len());
            rtc[..m].copy_from_slice(&rest[..m]);
        }
        Ok(())
    }

    fn av_info(&self) -> AvInfo {
        self.av
    }

    fn closed_itself(&self) -> bool {
        self.host.closed_itself
    }

    fn rumble(&self) -> Rumble {
        self.host.rumble.clone()
    }

    fn net(&self) -> Link {
        self.host.net.clone()
    }

    fn start_link(&mut self, client_id: u16) {
        let _a = Active::bind(&mut self.host);
        unsafe { begin_link(client_id) };
    }

    fn pump_link(&mut self) {
        let _a = Active::bind(&mut self.host);
        unsafe { drain_link() };
    }

    fn stop_link(&mut self) {
        let _a = Active::bind(&mut self.host);
        unsafe { halt_link() };
    }
}

#[cfg(test)]
#[path = "hardware_tests.rs"]
mod hardware_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::CStr;

    fn host_with(options: HashMap<String, CString>, options_dirty: bool) -> Box<Host> {
        Box::new(Host {
            video: vec![0; VIDEO_BYTES],
            format: PixelFormat::Xrgb8888,
            hardware: None,
            audio: Vec::new(),
            inputs: [0; 2],
            system_dir: CString::new(".").unwrap(),
            save_dir: CString::new(".").unwrap(),
            rumble: Rumble::default(),
            asked_for_rumble: false,
            closed_itself: false,
            aspect: 4.0 / 3.0,
            fit_tick: 0,
            skipping: false,
            answers_av: false,
            whole_frames: false,
            disk: None,
            sticks: [0; 4],
            netpacket: None,
            net: Link::default(),
            net_peer: None,
            audio_status: None,
            options,
            options_dirty,
            declared: HashMap::new(),
            memory: Vec::new(),
            declared_desc: HashMap::new(),
            declared_default: HashMap::new(),
            native: None,
            touch: None,
        })
    }

    fn test_ra_descriptor(
        memory: &mut [u8],
        start: usize,
        offset: usize,
        len: usize,
    ) -> MemoryDescriptor {
        MemoryDescriptor {
            flags: 0,
            ptr: memory.as_mut_ptr().cast(),
            offset,
            start,
            select: 0,
            disconnect: 0,
            len,
            addrspace: ptr::null(),
        }
    }

    #[test]
    fn gb_and_gbc_memory_windows_respect_validity_and_extended_wram() {
        let mut wram = vec![0x15u8; 0x8000];
        let mut hram = vec![0x87u8; 0x80];
        let mut oam = vec![0x55u8; 0xa0];
        let regions = vec![
            test_ra_descriptor(&mut wram, 0xc000, 0, 0x1000),
            test_ra_descriptor(&mut wram, 0xd000, 0x1000, 0x1000),
            test_ra_descriptor(&mut wram, 0x10000, 0x2000, 0x6000),
            test_ra_descriptor(&mut hram, 0xff80, 0, 0x7f),
            test_ra_descriptor(&mut oam, 0xfe00, 0, 0xa0),
        ];
        let mut ram = vec![0xCC; 0x58000];
        let mut coverage = vec![0; 0x17000];
        assert!(copy_gb_achievement_map(&regions, &mut ram, &mut coverage) > 0);
        assert_eq!(ram[0xc000], 0x15);
        assert_eq!(ram[0x10000], 0x15);
        assert_eq!(ram[0xff80], 0x87);
        assert_eq!(coverage[0xc000], 1);
        assert_eq!(coverage[0xe000], 0, "echo RAM is never taken for game RAM");
        assert_eq!(coverage[0xff7f], 0);
        assert_eq!(coverage[0xff80], 1);
        assert_eq!(coverage[0x16fff], 0);
    }

    #[test]
    fn gba_memory_regions_are_copied_in_retroachievements_order() {
        let mut iwram = vec![0x11u8; 0x8000];
        let mut ewram = vec![0x22u8; 0x40000];
        let mut sram = vec![0x33u8; 0x10000];
        let map = vec![
            test_ra_descriptor(&mut iwram, 0x0300_0000, 0, 0x8000),
            test_ra_descriptor(&mut ewram, 0x0200_0000, 0, 0x40000),
            test_ra_descriptor(&mut sram, 0x0e00_0000, 0, 0x10000),
        ];
        let mut ram = vec![0xEE; 0x58000];
        assert_eq!(
            copy_gba_achievement_map(&map, &mut ram),
            [0x8000, 0x40000, 0x10000]
        );
        assert!(ram[..0x8000].iter().all(|b| *b == 0x11));
        assert!(ram[0x8000..0x48000].iter().all(|b| *b == 0x22));
        assert!(ram[0x48000..].iter().all(|b| *b == 0x33));
    }

    #[test]
    fn gba_split_ewram_uses_every_window_and_stops_at_a_missing_page() {
        let mut ewram = vec![0x37u8; 0x10000];
        let first = test_ra_descriptor(&mut ewram, 0x0200_0000, 0, 0x8000);
        let third = test_ra_descriptor(&mut ewram, 0x0201_0000, 0x8000, 0x8000);
        let mut ram = vec![0xEE; 0x58000];
        assert_eq!(
            copy_gba_achievement_map(&[first, third], &mut ram),
            [0, 0x8000, 0]
        );
        assert_eq!(ram[0x8000 + 0x8000], 0xEE);
        let malformed = test_ra_descriptor(&mut ewram, 0x0300_0000, usize::MAX - 2, 0x8000);
        assert_eq!(copy_gba_achievement_map(&[malformed], &mut ram), [0, 0, 0]);
    }

    #[test]
    fn every_home_map_fits_the_achievement_window() {
        for console in [1, 3, 7, 11, 15, 27] {
            let map = home_map(console).expect("mapped console");
            assert!(
                map.ram <= map.mirror_to && map.mirror_to <= map.save_at,
                "{console}"
            );
            assert!(map.save_at + map.save_max <= 0x40000, "{console}");
        }
        assert!(home_map(5).is_none() && home_map(4).is_none());
        assert!(home_map(27).unwrap().host_words && !home_map(1).unwrap().host_words);
    }

    #[test]
    fn memory_maps_are_kept_replaced_and_bounded() {
        let mut host = host_with(HashMap::new(), false);
        let mut iwram = vec![0x37u8; 0x8000];
        let desc = test_ra_descriptor(&mut iwram, 0x0300_0000, 0, 0x8000);
        let map = MemoryMap {
            descriptors: &desc,
            num_descriptors: 1,
        };
        let empty = MemoryMap {
            descriptors: ptr::null(),
            num_descriptors: 0,
        };
        let malformed = MemoryMap {
            descriptors: ptr::null(),
            num_descriptors: 1,
        };
        let enormous = MemoryMap {
            descriptors: ptr::null(),
            num_descriptors: 1025,
        };
        let set = |host: &mut Host, map: &MemoryMap| {
            let _active = Active::bind(host);
            unsafe { environment(SET_MEMORY_MAPS, (map as *const MemoryMap).cast_mut().cast()) }
        };
        assert!(set(&mut host, &map));
        assert_eq!((host.memory.len(), host.memory[0].start), (1, 0x0300_0000));
        assert!(!set(&mut host, &malformed));
        assert!(!set(&mut host, &enormous));
        assert_eq!(host.memory.len(), 1);
        assert!(set(&mut host, &empty));
        assert!(host.memory.is_empty());
    }

    #[test]
    fn finalburn_neo_cheat_options_keep_their_names_and_order() {
        let mut host = host_with(HashMap::new(), false);
        let (a, _ak, _av) = declaration(
            "fbneo-cheat-12-mslug-Infinite_Time",
            "[Cheat][mslug] Infinite Time; 0 - Disabled|1 - Enabled",
        );
        let list = [a, end_of_list()];
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_VARIABLES, list.as_ptr() as *mut c_void) }
        };
        assert!(ok);
        assert_eq!(
            host.declared_desc.get("fbneo-cheat-12-mslug-Infinite_Time").map(String::as_str),
            Some("[Cheat][mslug] Infinite Time")
        );
        assert_eq!(option_cheat_name("[Cheat][mslug] Infinite Time"), "Infinite Time");
        assert_eq!(option_cheat_name("Plain"), "Plain");
        assert_eq!(option_cheat_number("fbneo-cheat-12-mslug-Infinite_Time"), 12);
        assert_eq!(option_cheat_number("fbneo-cheat-x"), u32::MAX);
    }

    #[test]
    fn a_preset_is_checked_against_options_declared_in_load_game() {
        let preset = HashMap::from([
            ("fbneo-frameskip".to_string(), CString::new("0").unwrap()),
            ("fbneo-typo".to_string(), CString::new("1").unwrap()),
        ]);
        let mut host = host_with(preset, false);
        assert_eq!(log_declared(&host.declared, &host.options), 0);
        let (a, _ak, _av) = declaration("fbneo-frameskip", "Frameskip; 0|1|2");
        let list = [a, end_of_list()];
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_VARIABLES, list.as_ptr() as *mut c_void) }
        };
        assert!(ok);
        assert_eq!(log_declared(&host.declared, &host.options), 1);
    }

    fn declaration(key: &str, value: &str) -> (Variable, CString, CString) {
        let key = CString::new(key).unwrap();
        let value = CString::new(value).unwrap();
        let var = Variable {
            key: key.as_ptr(),
            value: value.as_ptr(),
        };
        (var, key, value)
    }

    fn end_of_list() -> Variable {
        Variable {
            key: ptr::null(),
            value: ptr::null(),
        }
    }

    #[test]
    fn set_variables_records_what_the_core_declared() {
        let mut host = host_with(HashMap::new(), false);
        let (a, _ak, _av) = declaration("mgba_sgb_borders", "Use Super Game Boy Borders; ON|OFF");
        let (b, _bk, _bv) =
            declaration("mgba_gb_colors_preset", "Game Boy Palette Preset; 0|1|2|3");
        let list = [a, b, end_of_list()];
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_VARIABLES, list.as_ptr() as *mut c_void) }
        };

        assert!(ok);
        assert_eq!(
            host.declared.get("mgba_sgb_borders").map(Vec::as_slice),
            Some(["ON".to_string(), "OFF".to_string()].as_slice())
        );
        assert_eq!(
            host.declared
                .get("mgba_gb_colors_preset")
                .map(Vec::as_slice),
            Some(["0", "1", "2", "3"].map(str::to_string).as_slice())
        );
        assert_eq!(
            host.declared.len(),
            2,
            "the walk ran past the terminator and read whatever was after it"
        );
        assert!(
            !host.declared.contains_key("mgba_sgb_border"),
            "a key the core never declared came back declared"
        );
    }

    #[test]
    fn set_variables_with_no_list_declares_nothing() {
        let mut host = host_with(HashMap::new(), false);
        host.declared
            .insert("stale".to_string(), vec!["x".to_string()]);

        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_VARIABLES, ptr::null_mut()) }
        };

        assert!(ok);
        assert!(host.declared.is_empty(), "a stale declaration survived");
    }

    #[test]
    fn get_variable_writes_the_options_pointer_for_the_core_to_read() {
        let mut options = HashMap::new();
        options.insert("gpsp_serial".to_string(), CString::new("rfu").unwrap());
        let mut host = host_with(options, false);
        let _active = Active::bind(&mut host);

        let key = CString::new("gpsp_serial").unwrap();
        let mut var = Variable {
            key: key.as_ptr(),
            value: ptr::null(),
        };
        let ok = unsafe { environment(GET_VARIABLE, &mut var as *mut Variable as *mut c_void) };

        assert!(ok);
        let value = unsafe { CStr::from_ptr(var.value) };
        assert_eq!(value.to_str().unwrap(), "rfu");
    }

    fn declare(host: &mut Host, decls: &[(&str, &str)]) {
        let owned: Vec<_> = decls.iter().map(|(k, v)| declaration(k, v)).collect();
        let mut list: Vec<Variable> = owned
            .iter()
            .map(|(v, _, _)| Variable {
                key: v.key,
                value: v.value,
            })
            .collect();
        list.push(end_of_list());
        let _active = Active::bind(host);
        assert!(unsafe { environment(SET_VARIABLES, list.as_mut_ptr() as *mut c_void) });
    }

    fn get(host: &mut Host, key: &str) -> (bool, *const c_char) {
        let key = CString::new(key).unwrap();
        let mut var = Variable {
            key: key.as_ptr(),
            value: ptr::null(),
        };
        let _active = Active::bind(host);
        let ok = unsafe { environment(GET_VARIABLE, &mut var as *mut Variable as *mut c_void) };
        (ok, var.value)
    }

    #[test]
    fn get_variable_answers_the_declared_default_for_a_key_the_preset_leaves_out() {
        let mut host = host_with(HashMap::new(), false);
        declare(
            &mut host,
            &[
                ("melonds_jit_enable", "JIT Enable; enabled|disabled"),
                (
                    "melonds_threaded_renderer",
                    "Threaded software renderer; disabled|enabled",
                ),
            ],
        );

        let (ok, value) = get(&mut host, "melonds_jit_enable");
        assert!(ok, "a declared key got no answer");
        assert_eq!(
            unsafe { CStr::from_ptr(value) }.to_str().unwrap(),
            "enabled"
        );
        let (ok, value) = get(&mut host, "melonds_threaded_renderer");
        assert!(ok);
        assert_eq!(
            unsafe { CStr::from_ptr(value) }.to_str().unwrap(),
            "disabled"
        );
    }

    #[test]
    fn get_variable_default_pointer_stays_the_same_between_calls() {
        let mut host = host_with(HashMap::new(), false);
        declare(
            &mut host,
            &[("melonds_jit_enable", "JIT Enable; enabled|disabled")],
        );

        let (_, first) = get(&mut host, "melonds_jit_enable");
        let (_, second) = get(&mut host, "melonds_jit_enable");
        assert_eq!(first, second, "the default was handed out from a temporary");
        assert_eq!(
            unsafe { CStr::from_ptr(first) }.to_str().unwrap(),
            "enabled"
        );
    }

    #[test]
    fn get_variable_prefers_the_preset_over_the_declared_default() {
        let mut options = HashMap::new();
        options.insert(
            "melonds_console_mode".to_string(),
            CString::new("DSi").unwrap(),
        );
        let mut host = host_with(options, false);
        declare(
            &mut host,
            &[("melonds_console_mode", "Console Mode; DS|DSi")],
        );

        let (ok, value) = get(&mut host, "melonds_console_mode");
        assert!(ok);
        assert_eq!(unsafe { CStr::from_ptr(value) }.to_str().unwrap(), "DSi");
    }

    #[test]
    fn get_variable_forgets_the_defaults_when_the_core_clears_its_declarations() {
        let mut host = host_with(HashMap::new(), false);
        declare(
            &mut host,
            &[("melonds_jit_enable", "JIT Enable; enabled|disabled")],
        );
        {
            let _active = Active::bind(&mut host);
            assert!(unsafe { environment(SET_VARIABLES, ptr::null_mut()) });
        }

        let (ok, value) = get(&mut host, "melonds_jit_enable");
        assert!(!ok, "a cleared declaration still answered");
        assert!(value.is_null());
    }

    #[test]
    fn get_variable_has_no_default_for_a_declaration_without_values() {
        let mut host = host_with(HashMap::new(), false);
        declare(&mut host, &[("odd_key", "no values here")]);

        let (ok, value) = get(&mut host, "odd_key");
        assert!(!ok);
        assert!(value.is_null());
    }

    #[test]
    fn get_variable_reports_false_for_an_unknown_key() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);

        let key = CString::new("nope").unwrap();
        let mut var = Variable {
            key: key.as_ptr(),
            value: ptr::null(),
        };
        let ok = unsafe { environment(GET_VARIABLE, &mut var as *mut Variable as *mut c_void) };

        assert!(!ok);
        assert!(var.value.is_null());
    }

    #[test]
    fn get_variable_update_reports_and_clears_the_dirty_flag() {
        let mut host = host_with(HashMap::new(), true);
        let _active = Active::bind(&mut host);

        let mut dirty = false;
        let ok =
            unsafe { environment(GET_VARIABLE_UPDATE, &mut dirty as *mut bool as *mut c_void) };
        assert!(ok);
        assert!(dirty, "first call must report the pending change");

        let mut dirty_again = true;
        let ok = unsafe {
            environment(
                GET_VARIABLE_UPDATE,
                &mut dirty_again as *mut bool as *mut c_void,
            )
        };
        assert!(ok);
        assert!(!dirty_again, "flag must be cleared after being read once");
    }

    #[test]
    fn get_variable_refuses_a_null_key() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);

        let mut var = Variable {
            key: ptr::null(),
            value: ptr::null(),
        };
        let ok = unsafe { environment(GET_VARIABLE, &mut var as *mut Variable as *mut c_void) };
        assert!(!ok);
    }

    thread_local! {
        static TEST_AUDIO_STATUS: RefCell<Vec<(bool, c_uint, bool)>> =
            const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn test_audio_status(active: bool, occupancy: c_uint, underrun: bool) {
        TEST_AUDIO_STATUS.with(|r| r.borrow_mut().push((active, occupancy, underrun)));
    }

    #[test]
    fn set_audio_buffer_status_callback_stores_what_the_core_hands_over() {
        let mut host = host_with(HashMap::new(), false);
        let mut cb = AudioBufferStatusCallback {
            callback: Some(test_audio_status),
        };
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe {
                environment(
                    SET_AUDIO_BUFFER_STATUS_CALLBACK,
                    &mut cb as *mut AudioBufferStatusCallback as *mut c_void,
                )
            }
        };

        assert!(ok, "refusing this turns the cores' frameskip off entirely");
        assert!(host.audio_status.is_some(), "the callback was never stored");
    }

    #[test]
    fn set_audio_buffer_status_callback_null_withdraws_it() {
        let mut host = host_with(HashMap::new(), false);
        host.audio_status = Some(test_audio_status);
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_AUDIO_BUFFER_STATUS_CALLBACK, ptr::null_mut()) }
        };

        assert!(ok, "withdrawing is a legal call and must be answered true");
        assert!(host.audio_status.is_none());
    }

    #[test]
    fn set_frame_skip_tells_the_core_to_skip_by_reporting_an_underrun() {
        TEST_AUDIO_STATUS.with(|r| r.borrow_mut().clear());
        let mut host = host_with(HashMap::new(), false);
        host.audio_status = Some(test_audio_status);
        {
            let _active = Active::bind(&mut host);
            unsafe {
                report_audio_status(true);
                report_audio_status(false);
            }
        }

        TEST_AUDIO_STATUS.with(|r| {
            assert_eq!(
                r.borrow().as_slice(),
                &[(true, 0, true), (true, 100, false)],
                "the skip and the draw did not read as an underrun and a healthy buffer"
            );
        });
    }

    #[test]
    fn a_console_core_hears_a_skipped_frame_will_go_unseen() {
        let mut host = host_with(HashMap::new(), false);
        let ask = |host: &mut Host| {
            let mut av: c_int = -1;
            let ok = {
                let _active = Active::bind(host);
                unsafe { environment(GET_AUDIO_VIDEO_ENABLE, &mut av as *mut c_int as *mut c_void) }
            };
            (ok, av)
        };
        assert!(!ask(&mut host).0, "a handheld core was answered, which it never was before");
        host.answers_av = true;
        assert_eq!(ask(&mut host), (true, AV_ENABLE_VIDEO | AV_ENABLE_AUDIO));
        host.skipping = true;
        assert_eq!(ask(&mut host), (true, AV_ENABLE_AUDIO), "a skipped frame still asked to be drawn");
    }

    #[test]
    fn set_frame_skip_is_a_noop_when_the_core_registered_no_callback() {
        TEST_AUDIO_STATUS.with(|r| r.borrow_mut().clear());
        let mut host = host_with(HashMap::new(), false);
        {
            let _active = Active::bind(&mut host);
            unsafe { report_audio_status(true) };
        }

        TEST_AUDIO_STATUS.with(|r| assert!(r.borrow().is_empty()));
    }

    thread_local! {
        static TEST_RECEIVED: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
        static TEST_RECEIVED_CLIENT_IDS: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
        static TEST_POLLS: Cell<u32> = const { Cell::new(0) };
        static TEST_START_CLIENT: Cell<Option<u16>> = const { Cell::new(None) };
        static TEST_STOP_CALLS: Cell<u32> = const { Cell::new(0) };
        static TEST_CONNECTED_CLIENT: Cell<Option<u16>> = const { Cell::new(None) };
        static TEST_DISCONNECTED_CLIENT: Cell<Option<u16>> = const { Cell::new(None) };
    }

    fn reset_test_netpacket_recorders() {
        TEST_RECEIVED.with(|r| r.borrow_mut().clear());
        TEST_RECEIVED_CLIENT_IDS.with(|c| c.borrow_mut().clear());
        TEST_POLLS.with(|p| p.set(0));
        TEST_START_CLIENT.with(|c| c.set(None));
        TEST_STOP_CALLS.with(|c| c.set(0));
        TEST_CONNECTED_CLIENT.with(|c| c.set(None));
        TEST_DISCONNECTED_CLIENT.with(|c| c.set(None));
    }

    unsafe extern "C" fn test_receive(buf: *const c_void, len: usize, client_id: u16) {
        let bytes = std::slice::from_raw_parts(buf as *const u8, len).to_vec();
        TEST_RECEIVED.with(|r| r.borrow_mut().push(bytes));
        TEST_RECEIVED_CLIENT_IDS.with(|c| c.borrow_mut().push(client_id));
    }

    unsafe extern "C" fn test_receive_reentrant(buf: *const c_void, len: usize, client_id: u16) {
        test_receive(buf, len, client_id);
        let reentrant = b"reentrant";
        netpacket_send(0, reentrant.as_ptr() as *const c_void, reentrant.len(), 0);
    }

    unsafe extern "C" fn test_start_reentrant(
        client_id: u16,
        _send: NetpacketSend,
        poll_receive: NetpacketPollReceive,
    ) {
        TEST_START_CLIENT.with(|c| c.set(Some(client_id)));
        poll_receive();
    }

    unsafe extern "C" fn test_poll() {
        TEST_POLLS.with(|p| p.set(p.get() + 1));
    }

    unsafe extern "C" fn test_start(
        client_id: u16,
        _send: NetpacketSend,
        _poll_receive: NetpacketPollReceive,
    ) {
        TEST_START_CLIENT.with(|c| c.set(Some(client_id)));
    }

    unsafe extern "C" fn test_stop() {
        TEST_STOP_CALLS.with(|c| c.set(c.get() + 1));
    }

    unsafe extern "C" fn test_connected(client_id: u16) -> bool {
        TEST_CONNECTED_CLIENT.with(|c| c.set(Some(client_id)));
        true
    }

    unsafe extern "C" fn test_disconnected(client_id: u16) {
        TEST_DISCONNECTED_CLIENT.with(|c| c.set(Some(client_id)));
    }

    fn test_netpacket_callback() -> NetpacketCallback {
        NetpacketCallback {
            start: Some(test_start),
            receive: Some(test_receive),
            stop: None,
            poll: Some(test_poll),
            connected: None,
            disconnected: None,
            protocol_version: ptr::null(),
        }
    }

    #[test]
    fn set_netpacket_interface_stores_the_callback_the_core_hands_over() {
        let mut host = host_with(HashMap::new(), false);
        let mut cb = test_netpacket_callback();
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe {
                environment(
                    SET_NETPACKET_INTERFACE,
                    &mut cb as *mut NetpacketCallback as *mut c_void,
                )
            }
        };

        assert!(ok);
        assert!(host.netpacket.is_some(), "the callback was never stored");
    }

    #[test]
    fn set_netpacket_interface_null_data_withdraws_the_interface() {
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        let ok = {
            let _active = Active::bind(&mut host);
            unsafe { environment(SET_NETPACKET_INTERFACE, ptr::null_mut()) }
        };

        assert!(ok, "withdrawing is a legal call and must be answered true");
        assert!(
            host.netpacket.is_none(),
            "a NULL data pointer must clear a previously registered callback"
        );
    }

    #[test]
    fn netpacket_send_pushes_the_cores_packet_onto_outbound() {
        let mut host = host_with(HashMap::new(), false);
        let packet = b"link cable byte";
        {
            let _active = Active::bind(&mut host);
            unsafe {
                netpacket_send(
                    NETPACKET_RELIABLE,
                    packet.as_ptr() as *const c_void,
                    packet.len(),
                    0,
                )
            };
        }

        assert_eq!(host.net.take_outbound().as_deref(), Some(&packet[..]));
        assert_eq!(host.net.take_outbound(), None, "only one packet was sent");
    }

    #[test]
    fn netpacket_send_ignores_a_null_or_empty_packet() {
        let mut host = host_with(HashMap::new(), false);
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_send(0, ptr::null(), 4, 0) };
            unsafe { netpacket_send(0, [1u8].as_ptr() as *const c_void, 0, 0) };
        }

        assert_eq!(
            host.net.take_outbound(),
            None,
            "a null buffer or zero length must not enqueue a phantom packet"
        );
    }

    #[test]
    fn netpacket_poll_receive_drains_inbound_into_the_cores_receive_in_order() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.set_active(true);
        host.net_peer = Some(1);
        host.net.push_inbound(b"first".to_vec());
        host.net.push_inbound(b"second".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        TEST_RECEIVED.with(|r| {
            assert_eq!(
                r.borrow().as_slice(),
                &[b"first".to_vec(), b"second".to_vec()],
                "order was not kept"
            );
        });
        assert_eq!(host.net.take_inbound(), None, "queue must be drained");
    }

    #[test]
    fn netpacket_poll_receive_does_nothing_without_a_receive_callback() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.net.set_active(true);
        host.net.push_inbound(b"stranded".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        TEST_RECEIVED.with(|r| assert!(r.borrow().is_empty()));
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"stranded"[..]),
            "with nowhere to hand the packet it must be left queued, not dropped"
        );
    }

    #[test]
    fn netpacket_poll_receive_does_nothing_once_the_session_is_no_longer_active() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.push_inbound(b"stale".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        TEST_RECEIVED.with(|r| assert!(r.borrow().is_empty(), "an ended session reached the core"));
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"stale"[..]),
            "the packet must be left queued, not delivered to a session that already ended"
        );
    }

    #[test]
    fn netpacket_poll_receive_does_nothing_without_a_recorded_peer() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.set_active(true);
        host.net.push_inbound(b"orphaned".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        TEST_RECEIVED.with(|r| {
            assert!(
                r.borrow().is_empty(),
                "a packet must not be delivered with no peer to tag it"
            )
        });
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"orphaned"[..]),
            "the packet must be left queued, not delivered mislabelled as our own id"
        );
    }

    #[test]
    fn netpacket_poll_receive_tags_packets_with_the_peers_client_id() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }
        reset_test_netpacket_recorders();
        host.net.push_inbound(b"from the peer".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        TEST_RECEIVED_CLIENT_IDS.with(|c| {
            assert_eq!(
                c.borrow().as_slice(),
                &[1],
                "packets must be tagged with the peer's id, not the host's own"
            );
        });
    }

    #[test]
    fn drain_link_hands_the_core_everything_waiting_then_polls() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.set_active(true);
        host.net_peer = Some(1);
        host.net.push_inbound(b"queued".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| assert_eq!(r.borrow().as_slice(), &[b"queued".to_vec()]));
        TEST_POLLS.with(|p| assert_eq!(p.get(), 1, "poll must run once a frame"));
    }

    #[test]
    fn drain_link_polls_even_with_nothing_inbound() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.set_active(true);
        host.net_peer = Some(1);
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_POLLS.with(|p| assert_eq!(p.get(), 1));
    }

    #[test]
    fn drain_link_skips_poll_when_the_core_offered_none() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            poll: None,
            ..test_netpacket_callback()
        });
        host.net.set_active(true);
        host.net_peer = Some(1);
        host.net.push_inbound(b"still delivered".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| {
            assert_eq!(r.borrow().as_slice(), &[b"still delivered".to_vec()]);
        });
        TEST_POLLS.with(|p| assert_eq!(p.get(), 0, "poll is optional and was not offered"));
    }

    #[test]
    fn drain_link_is_a_noop_when_the_core_never_registered_netpacket() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.net.set_active(true);
        host.net.push_inbound(b"nobody asked".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| assert!(r.borrow().is_empty()));
        TEST_POLLS.with(|p| assert_eq!(p.get(), 0));
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"nobody asked"[..]),
            "with no registered core the packet must be left queued, not lost"
        );
    }

    #[test]
    fn drain_link_does_nothing_once_the_session_is_no_longer_active() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.push_inbound(b"stale".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| assert!(r.borrow().is_empty(), "an ended session reached the core"));
        TEST_POLLS.with(|p| assert_eq!(p.get(), 0, "an ended session must not be polled either"));
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"stale"[..]),
            "the packet must be left queued, not delivered to a session that already ended"
        );
    }

    #[test]
    fn drain_link_does_nothing_without_a_recorded_peer() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        host.net.set_active(true);
        host.net.push_inbound(b"orphaned".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| {
            assert!(
                r.borrow().is_empty(),
                "a packet must not be delivered with no peer to tag it"
            )
        });
        TEST_POLLS.with(|p| {
            assert_eq!(
                p.get(),
                0,
                "must not even poll with no peer to tag a receive"
            )
        });
        assert_eq!(
            host.net.take_inbound().as_deref(),
            Some(&b"orphaned"[..]),
            "the packet must be left queued, not delivered mislabelled as our own id"
        );
    }

    #[test]
    fn drain_link_tags_packets_with_the_peers_client_id() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }
        reset_test_netpacket_recorders();
        host.net.push_inbound(b"from the peer".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED_CLIENT_IDS.with(|c| {
            assert_eq!(
                c.borrow().as_slice(),
                &[1],
                "packets must be tagged with the peer's id, not our own"
            );
        });
    }

    #[test]
    fn drain_link_survives_the_reentrancy_gpsp_documents() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            receive: Some(test_receive_reentrant),
            ..test_netpacket_callback()
        });
        host.net.set_active(true);
        host.net_peer = Some(1);
        host.net.push_inbound(b"queued".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { drain_link() };
        }

        TEST_RECEIVED.with(|r| assert_eq!(r.borrow().as_slice(), &[b"queued".to_vec()]));
        assert_eq!(
            host.net.take_outbound().as_deref(),
            Some(&b"reentrant"[..]),
            "the reentrant netpacket_send call must still reach outbound"
        );
    }

    #[test]
    fn netpacket_poll_receive_survives_the_reentrancy_gpsp_documents() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            receive: Some(test_receive_reentrant),
            ..test_netpacket_callback()
        });
        host.net.set_active(true);
        host.net_peer = Some(1);
        host.net.push_inbound(b"queued".to_vec());
        {
            let _active = Active::bind(&mut host);
            unsafe { netpacket_poll_receive() };
        }

        assert_eq!(host.net.take_outbound().as_deref(), Some(&b"reentrant"[..]));
    }

    #[test]
    fn begin_link_survives_a_core_that_reenters_from_start() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            start: Some(test_start_reentrant),
            ..test_netpacket_callback()
        });
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }

        TEST_START_CLIENT.with(|c| assert_eq!(c.get(), Some(0)));
        assert!(host.net.is_active());
    }

    #[test]
    fn begin_link_hands_the_core_its_client_id_and_marks_the_session_active() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());
        assert!(
            !host.net.is_active(),
            "a fresh link is not backing a session"
        );
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(1) };
        }

        TEST_START_CLIENT.with(|c| assert_eq!(c.get(), Some(1), "client id was not forwarded"));
        assert!(
            host.net.is_active(),
            "starting a session must mark the link active"
        );
    }

    #[test]
    fn begin_link_is_a_noop_when_the_core_never_registered_netpacket() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }

        TEST_START_CLIENT.with(|c| assert_eq!(c.get(), None, "nothing to start, nothing called"));
        assert!(!host.net.is_active());
    }

    #[test]
    fn begin_link_calls_connected_with_the_peers_client_id() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            connected: Some(test_connected),
            ..test_netpacket_callback()
        });
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }

        TEST_CONNECTED_CLIENT.with(|c| {
            assert_eq!(
                c.get(),
                Some(1),
                "connected was not called with the peer's id"
            )
        });
    }

    #[test]
    fn begin_link_is_fine_with_no_connected_callback() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());

        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(0) };
        }

        assert!(
            host.net.is_active(),
            "a missing connected callback must not stop the session from starting"
        );
    }

    #[test]
    fn halt_link_calls_the_cores_stop_when_it_registered_one() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            stop: Some(test_stop),
            ..test_netpacket_callback()
        });
        {
            let _active = Active::bind(&mut host);
            unsafe { halt_link() };
        }

        TEST_STOP_CALLS.with(|c| assert_eq!(c.get(), 1, "stop was never called"));
    }

    #[test]
    fn halt_link_is_a_noop_when_the_core_never_offered_a_stop() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(test_netpacket_callback());

        {
            let _active = Active::bind(&mut host);
            unsafe { halt_link() };
        }

        TEST_STOP_CALLS.with(|c| assert_eq!(c.get(), 0));
    }

    #[test]
    fn halt_link_calls_disconnected_with_the_peers_client_id() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            disconnected: Some(test_disconnected),
            ..test_netpacket_callback()
        });
        {
            let _active = Active::bind(&mut host);
            unsafe { begin_link(1) };
        }
        {
            let _active = Active::bind(&mut host);
            unsafe { halt_link() };
        }

        TEST_DISCONNECTED_CLIENT.with(|c| {
            assert_eq!(
                c.get(),
                Some(0),
                "disconnected was not called with the peer's id"
            )
        });
    }

    #[test]
    fn halt_link_does_not_call_disconnected_when_no_session_ever_started() {
        reset_test_netpacket_recorders();
        let mut host = host_with(HashMap::new(), false);
        host.netpacket = Some(NetpacketCallback {
            disconnected: Some(test_disconnected),
            ..test_netpacket_callback()
        });

        {
            let _active = Active::bind(&mut host);
            unsafe { halt_link() };
        }

        TEST_DISCONNECTED_CLIENT.with(|c| assert_eq!(c.get(), None, "nothing was ever connected"));
    }

    #[test]
    fn input_state_answers_each_port_from_its_own_mask() {
        let mut host = host_with(HashMap::new(), false);
        host.inputs = [ButtonMask::A, ButtonMask::B | ButtonMask::START];
        let _active = Active::bind(&mut host);

        let mask = |port| unsafe { input_state(port, DEVICE_JOYPAD, 0, JOYPAD_MASK) } as u16;
        assert_eq!(mask(0), ButtonMask::A);
        assert_eq!(mask(1), ButtonMask::B | ButtonMask::START);
    }

    #[test]
    fn input_state_answers_single_buttons_on_port_1() {
        let mut host = host_with(HashMap::new(), false);
        host.inputs = [0, ButtonMask::B];
        let _active = Active::bind(&mut host);

        let button = |id| unsafe { input_state(1, DEVICE_JOYPAD, 0, id) };
        assert_eq!(button(0), 1, "B is bit 0 of the libretro joypad");
        assert_eq!(button(8), 0, "A is not held on port 1");
    }

    #[test]
    fn input_state_answers_nothing_past_port_1() {
        let mut host = host_with(HashMap::new(), false);
        host.inputs = [u16::MAX, u16::MAX];
        let _active = Active::bind(&mut host);

        assert_eq!(unsafe { input_state(2, DEVICE_JOYPAD, 0, JOYPAD_MASK) }, 0);
    }

    #[test]
    fn the_touch_point_is_the_pointer_on_the_bottom_screen() {
        let mut host = host_with(HashMap::new(), false);
        host.native = Some((256, 384));
        host.touch = Some((0, 191));
        let _active = Active::bind(&mut host);
        let read = |id| unsafe { input_state(0, DEVICE_POINTER, 0, id) } as i64;
        // The pixel a core gets back from the pointer, by either of the two usual conversions
        // from -0x7fff..0x7fff: both must land on the same pixel.
        let back = |v: i64, size: i64| {
            let a = (v + 0x7fff) * size / 0xfffe;
            let b = (v + 0x8000) * size / 0x10000;
            assert_eq!(a, b, "the two conversions part ways at {v}");
            a
        };
        assert_eq!(back(read(POINTER_X), 256), 0);
        assert_eq!(back(read(POINTER_Y), 384), 383);
        assert_eq!(read(POINTER_PRESSED), 1);
        unsafe { with_host(|h| h.touch = Some((255, 0))) };
        assert_eq!(back(read(POINTER_X), 256), 255);
        assert_eq!(back(read(POINTER_Y), 384), 192);
        unsafe { with_host(|h| h.touch = Some((128, 96))) };
        assert_eq!(back(read(POINTER_X), 256), 128);
        assert_eq!(back(read(POINTER_Y), 384), 288);
        unsafe { with_host(|h| h.touch = None) };
        assert_eq!(read(POINTER_PRESSED), 0);
        assert_eq!(unsafe { input_state(1, DEVICE_POINTER, 0, POINTER_PRESSED) }, 0);
    }

    #[test]
    fn no_pointer_without_a_native_frame() {
        let mut host = host_with(HashMap::new(), false);
        host.touch = Some((10, 10));
        let _active = Active::bind(&mut host);
        assert_eq!(unsafe { input_state(0, DEVICE_POINTER, 0, POINTER_PRESSED) }, 0);
    }

    #[test]
    fn a_native_frame_is_kept_whole() {
        let mut host = host_with(HashMap::new(), false);
        host.native = Some((256, 384));
        host.video = vec![0; 256 * 384 * 4];
        let _active = Active::bind(&mut host);
        let frame: Vec<u8> = (0..256 * 384 * 4).map(|i| (i % 251) as u8).collect();
        unsafe { video_refresh(frame.as_ptr() as *const c_void, 256, 384, 256 * 4) };
        assert_eq!(unsafe { with_host(|h| h.video.clone()) }.unwrap(), frame);
    }

    #[test]
    fn a_native_frame_on_the_gpu_or_with_a_short_pitch_is_not_read() {
        let mut host = host_with(HashMap::new(), false);
        host.native = Some((256, 384));
        host.video = vec![7; 256 * 384 * 4];
        let _active = Active::bind(&mut host);
        unsafe { video_refresh(usize::MAX as *const c_void, 256, 384, 256 * 4) };
        let short: Vec<u8> = vec![1; 256 * 384 * 4];
        unsafe { video_refresh(short.as_ptr() as *const c_void, 256, 384, 255 * 4) };
        assert!(unsafe { with_host(|h| h.video.iter().all(|&b| b == 7)) }.unwrap());
        // Off the native path too: reading behind the GPU marker would fault.
        unsafe { with_host(|h| h.native = None) };
        unsafe { video_refresh(usize::MAX as *const c_void, 240, 160, 240 * 4) };
    }

    #[test]
    fn a_small_picture_is_centred_in_the_buffer() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);
        let frame = vec![0xffu8; 160 * 144 * 4];
        unsafe { video_refresh(frame.as_ptr() as *const c_void, 160, 144, 160 * 4) };

        let lit =
            |x: usize, y: usize| unsafe { with_host(|h| h.video[(y * 240 + x) * 4]) }.unwrap() != 0;
        assert!(lit(40, 8), "the top left of the picture is not at (40, 8)");
        assert!(lit(199, 151), "the bottom right is not at (199, 151)");
        assert!(!lit(39, 8), "the picture starts one column too early");
        assert!(!lit(40, 7), "the picture starts one row too early");
    }

    #[test]
    fn the_margin_is_cleared_when_the_picture_shrinks() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);
        unsafe {
            let full = vec![0xffu8; 240 * 160 * 4];
            video_refresh(full.as_ptr() as *const c_void, 240, 160, 240 * 4);
            let small = vec![0x11u8; 160 * 144 * 4];
            video_refresh(small.as_ptr() as *const c_void, 160, 144, 160 * 4);
        }
        let corner = unsafe { with_host(|h| h.video[0]) }.unwrap();
        assert_eq!(corner, 0, "the previous picture is still in the margin");
    }

    fn gradient(w: usize, h: usize) -> Vec<u8> {
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                px[o] = x as u8;
                px[o + 1] = y as u8;
                px[o + 2] = (x ^ y) as u8;
            }
        }
        px
    }

    #[test]
    fn a_full_size_picture_is_unmoved() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);
        let frame = gradient(GBA_W as usize, GBA_H as usize);
        unsafe {
            video_refresh(
                frame.as_ptr() as *const c_void,
                GBA_W,
                GBA_H,
                GBA_W as usize * 4,
            )
        };

        assert_eq!(unsafe { with_host(|h| h.video.clone()) }.unwrap(), frame);
    }

    #[test]
    fn get_can_dupe_tells_a_core_the_frontend_keeps_the_last_frame() {
        assert_eq!(GET_CAN_DUPE, 3);

        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);

        let mut can_dupe = false;
        let ok = unsafe { environment(GET_CAN_DUPE, &mut can_dupe as *mut bool as *mut c_void) };

        assert!(ok, "a core that asks has to be answered, not ignored");
        assert!(
            can_dupe,
            "the frontend does keep the last frame, so it must say so"
        );
    }

    #[test]
    fn get_can_dupe_refuses_a_null_pointer() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);

        assert!(!unsafe { environment(GET_CAN_DUPE, ptr::null_mut()) });
    }

    #[test]
    fn a_duplicate_frame_leaves_the_previous_picture_exactly_as_it_was() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);
        let frame = gradient(GBA_W as usize, GBA_H as usize);
        unsafe {
            video_refresh(
                frame.as_ptr() as *const c_void,
                GBA_W,
                GBA_H,
                GBA_W as usize * 4,
            );
            video_refresh(ptr::null(), GBA_W, GBA_H, GBA_W as usize * 4);
        }

        assert_eq!(
            unsafe { with_host(|h| h.video.clone()) }.unwrap(),
            frame,
            "a duplicate frame changed the picture instead of keeping it"
        );
    }

    #[test]
    fn a_duplicate_frame_keeps_a_centred_game_boy_picture_where_it_is() {
        let mut host = host_with(HashMap::new(), false);
        let _active = Active::bind(&mut host);
        let frame = gradient(160, 144);
        unsafe { video_refresh(frame.as_ptr() as *const c_void, 160, 144, 160 * 4) };
        let drawn = unsafe { with_host(|h| h.video.clone()) }.unwrap();

        unsafe {
            video_refresh(ptr::null(), 160, 144, 160 * 4);
            video_refresh(ptr::null(), 160, 144, 160 * 4);
        }

        let kept = unsafe { with_host(|h| h.video.clone()) }.unwrap();
        assert_eq!(kept, drawn, "the picture did not survive two duplicates");
        let lit = (58 * GBA_W as usize + 140) * 4;
        assert_eq!(
            &kept[lit..lit + 3],
            &[100u8, 50, 100 ^ 50],
            "the picture was blanked or moved where a duplicate should have kept it"
        );
    }

    /// A home console's core with nothing behind it: every frame it runs is a 256x224 picture.
    pub(super) fn console_core() -> LibretroCore {
        unsafe extern "C" fn nothing() {}
        unsafe extern "C" fn version() -> c_uint {
            API_VERSION
        }
        unsafe extern "C" fn av(_: *mut SystemAvInfo) {}
        unsafe extern "C" fn environment(_: EnvironmentFn) {}
        unsafe extern "C" fn video(_: VideoRefreshFn) {}
        unsafe extern "C" fn sample(_: AudioSampleFn) {}
        unsafe extern "C" fn batch(_: AudioBatchFn) {}
        unsafe extern "C" fn poll(_: InputPollFn) {}
        unsafe extern "C" fn state(_: InputStateFn) {}
        unsafe extern "C" fn port(_: c_uint, _: c_uint) {}
        unsafe extern "C" fn load(_: *const GameInfo) -> bool {
            true
        }
        unsafe extern "C" fn draw() {
            let frame = [0x55u8; 256 * 224 * 4];
            video_refresh(frame.as_ptr().cast(), 256, 224, 256 * 4);
        }
        unsafe extern "C" fn size() -> usize {
            0
        }
        unsafe extern "C" fn save(_: *mut c_void, _: usize) -> bool {
            false
        }
        unsafe extern "C" fn restore(_: *const c_void, _: usize) -> bool {
            false
        }
        unsafe extern "C" fn memory(_: c_uint) -> *mut c_void {
            ptr::null_mut()
        }
        unsafe extern "C" fn memory_size(_: c_uint) -> usize {
            0
        }
        #[cfg(windows)]
        let lib = libloading::os::windows::Library::this().unwrap();
        #[cfg(unix)]
        let lib = libloading::os::unix::Library::this();
        LibretroCore {
            api: Api {
                init: nothing,
                deinit: nothing,
                api_version: version,
                get_system_av_info: av,
                set_environment: environment,
                set_video_refresh: video,
                set_audio_sample: sample,
                set_audio_sample_batch: batch,
                set_input_poll: poll,
                set_input_state: state,
                set_controller_port_device: port,
                load_game: load,
                unload_game: nothing,
                reset: nothing,
                run: draw,
                serialize_size: size,
                serialize: save,
                unserialize: restore,
                get_memory_data: memory,
                get_memory_size: memory_size,
                cheat_reset: None,
                cheat_set: None,
            },
            host: host_with(HashMap::new(), false),
            rom: Vec::new(),
            rom_path: None,
            av: AvInfo {
                fps: 0.0,
                sample_rate: 0.0,
            },
            loaded: false,
            state_size: None,
            takes_xy: false,
            keeps_states: true,
            port_device: DEVICE_JOYPAD,
            second_pad: false,
            second: ButtonMask::default(),
            lib: std::mem::ManuallyDrop::new(lib.into()),
            card: None,
            keep_mapped: true,
        }
    }

    #[test]
    fn ds_dreamcast_and_psp_achievement_regions_borrow_only_their_own_ram() {
        use std::cell::RefCell;
        thread_local! {
            static WORK: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        }
        unsafe extern "C" fn data(id: c_uint) -> *mut c_void {
            assert_eq!(id, MEMORY_SYSTEM_RAM);
            WORK.with(|ram| ram.borrow_mut().as_mut_ptr().cast())
        }
        unsafe extern "C" fn size(id: c_uint) -> usize {
            assert_eq!(id, MEMORY_SYSTEM_RAM);
            WORK.with(|ram| ram.borrow().len())
        }
        let mut core = console_core();
        core.api.get_memory_data = data;
        core.api.get_memory_size = size;
        assert!(core.achievement_regions(18)[0].1.is_empty());
        core.loaded = true;
        for (console, size) in [(18, 0x40_0000), (40, 0x100_0000), (41, 0x200_0000)] {
            WORK.with(|ram| {
                let mut ram = ram.borrow_mut();
                ram.resize(size - 1, 0);
            });
            assert!(core.achievement_regions(console)[0].1.is_empty());
            WORK.with(|ram| {
                let mut ram = ram.borrow_mut();
                ram.resize(size + 1, 0);
                ram[size - 1] = 77;
            });
            let regions = core.achievement_regions(console);
            assert_eq!(regions[0].0, 0);
            assert_eq!(regions[0].1.len(), size);
            assert_eq!(regions[0].1[size - 1], 77);
            assert!(regions[1].1.is_empty());
        }
    }

    /// Held by the tests that load a game, which touches the picture all cores share.
    pub(super) static PICTURE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_core_with_a_card_folder_saves_on_the_card() {
        let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        let mut core = console_core();
        core.set_card_folder(d.path().join("vmu"));
        core.load(Path::new("First.chd")).unwrap();
        assert_eq!(core.save_ram(), None);
        let save = vec![0x33; 128 * 1024];
        core.load_save_ram(&save).unwrap();
        assert_eq!(std::fs::read(d.path().join("vmu/First/vmu0.bin")).unwrap(), save);
        assert_eq!(core.save_ram(), Some(save));
        assert!(core.load_save_ram(b"short").is_err());
        core.load(Path::new("Second.chd")).unwrap();
        assert_eq!(core.save_ram(), None, "the card of the game before");
    }

    #[test]
    fn a_second_pad_is_plugged_in_only_when_asked_for() {
        static PLUGGED: std::sync::Mutex<Vec<(c_uint, c_uint)>> = std::sync::Mutex::new(Vec::new());
        unsafe extern "C" fn plug(port: c_uint, device: c_uint) {
            PLUGGED.lock().unwrap().push((port, device));
        }
        let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
        for (asked, ports) in [(false, vec![(0, DEVICE_JOYPAD)]), (true, vec![(0, DEVICE_JOYPAD), (1, DEVICE_JOYPAD)])] {
            let mut core = console_core();
            core.api.set_controller_port_device = plug;
            if asked {
                core.plug_second_pad();
            }
            core.load(Path::new("Game.iso")).unwrap();
            assert_eq!(std::mem::take(&mut *PLUGGED.lock().unwrap()), ports);
        }
    }

    #[test]
    fn a_pad_plugged_in_during_a_game_is_plugged_once_and_heard() {
        static PLUGGED: std::sync::Mutex<Vec<(c_uint, c_uint)>> = std::sync::Mutex::new(Vec::new());
        unsafe extern "C" fn plug(port: c_uint, device: c_uint) {
            PLUGGED.lock().unwrap().push((port, device));
        }
        let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
        let mut core = console_core();
        core.api.set_controller_port_device = plug;
        core.load(Path::new("Game.iso")).unwrap();
        core.set_second_pad(None);
        assert_eq!(std::mem::take(&mut *PLUGGED.lock().unwrap()), [(0, DEVICE_JOYPAD)]);
        for held in [ButtonMask::A, ButtonMask::B] {
            core.set_second_pad(Some(ButtonMask(held)));
            core.run_frame(ButtonMask(ButtonMask::START));
            assert_eq!(core.host.inputs, [ButtonMask::START, held]);
        }
        core.set_second_pad(None);
        core.run_frame(ButtonMask(ButtonMask::START));
        assert_eq!(core.host.inputs, [ButtonMask::START, 0]);
        assert_eq!(std::mem::take(&mut *PLUGGED.lock().unwrap()), [(1, DEVICE_JOYPAD)]);
    }

    #[test]
    fn a_console_picture_never_outlives_its_game() {
        let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
        use crate::core::{hires_active, hires_publish, hires_swap};
        // As a renderer that has seen nothing yet: any picture left would be handed to it.
        let shown = || hires_swap(&mut 0, &mut Vec::new());
        let mut core = console_core();
        core.load(Path::new("First.iso")).unwrap();
        core.run_frame(ButtonMask::default());
        assert!(hires_active());
        assert_eq!(shown(), Some((256, 224)));

        core.unload();
        assert!(!hires_active(), "the picture stayed once its game was gone");
        assert_eq!(shown(), None);

        // One left by anything else goes as the next game loads, before its first frame.
        hires_publish(320, 240, |out| out.fill(0x33));
        core.load(Path::new("Second.iso")).unwrap();
        assert!(!hires_active(), "the next game starts on a picture that is not its own");
        assert_eq!(shown(), None);
        core.run_frame(ButtonMask::default());
        assert_eq!(shown(), Some((256, 224)));
    }
}
