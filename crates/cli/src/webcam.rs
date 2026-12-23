//! Receives HEVC or H.264 from the phone, decodes it and feeds the virtual webcam.

use crate::settings::{Info, Lens, Mode, Settings};
use crate::{Result, explain};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use pluglens_protocol::{FLAG_ACKS, FLAG_H264, FLAG_KEYFRAME, Kind, Packet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const DEVICE: &str = "/dev/video10";
const RETRY: Duration = Duration::from_millis(500);

pub const PREVIEW_SIZE: [usize; 2] = [960, 540];

/// The two directions of a connection, so that a command never waits for a video frame.
pub struct Link {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
}

#[derive(Default)]
pub struct State {
    pub settings: Settings,
    pub info: Option<Info>,
    pub streaming: bool,
    pub status: String,
    pub fps: f64,
    pub mbit: f64,
    /// RGBA at `PREVIEW_SIZE`; the window takes it out.
    pub preview: Option<gst::Buffer>,
    /// Leaves the virtual webcam alone, for testing while it is in use.
    pub no_webcam: bool,
    /// Asks `run` to stop.
    pub quit: bool,
}

/// Connects the streaming thread with the window.
#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    /// Set by the window: called when there is something new to draw.
    pub on_change: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let shared = Self::default();
        shared.lock().settings = settings;
        Arc::new(shared)
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn update(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        if let Some(notify) = self.on_change.get() {
            notify();
        }
    }
}

fn raw_caps(mode: &Mode) -> String {
    let (w, h) = mode.size();
    format!("video/x-raw,format=I420,width={w},height={h},pixel-aspect-ratio=1/1")
}

fn pipeline(description: &str) -> Result<gst::Pipeline> {
    gst::parse::launch(description)?
        .downcast::<gst::Pipeline>()
        .map_err(|_| "not a pipeline".into())
}

fn element<T: IsA<gst::Element>>(p: &gst::Pipeline, name: &str) -> T {
    p.by_name(name)
        .and_then(|e| e.downcast().ok())
        .expect("element is named in the pipeline text")
}

/// Returns the first error the pipeline has reported, if any.
fn check(p: &gst::Pipeline) -> Result<()> {
    let bus = p.bus().expect("pipelines have a bus");
    match bus.pop_filtered(&[gst::MessageType::Error]) {
        Some(m) => match m.view() {
            gst::MessageView::Error(e) => Err(e.error().to_string().into()),
            _ => Ok(()),
        },
        None => Ok(()),
    }
}

/// Stops the pipeline when dropped, which GStreamer requires.
struct Running(gst::Pipeline);

impl Running {
    fn start(p: gst::Pipeline) -> Result<Self> {
        let running = Self(p);
        if running.0.set_state(gst::State::Playing).is_err() {
            check(&running.0)?;
            return Err("the video pipeline did not start".into());
        }
        Ok(running)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}

/// The virtual webcam. It stays open while the mode is the same, so that apps keep it selected.
#[derive(Clone)]
struct Webcam {
    src: gst_app::AppSrc,
    last_push: Arc<Mutex<Instant>>,
}

impl Webcam {
    fn open(sink: &str, mode: &Mode) -> Result<(Running, Self)> {
        let (caps, fps) = (raw_caps(mode), mode.fps);
        let p = pipeline(&format!(
            "appsrc name=src is-live=true format=time do-timestamp=true \
               max-buffers=2 leaky-type=downstream caps={caps},framerate={fps}/1 \
             ! {sink} sync=false"
        ))?;
        let src = element(&p, "src");
        let running = Running::start(p)?;
        let last_push = Arc::new(Mutex::new(Instant::now()));
        Ok((running, Self { src, last_push }))
    }

    fn push(&self, frame: &gst::BufferRef) {
        let mut frame = frame.copy();
        let f = frame.make_mut();
        f.set_pts(None);
        f.set_dts(None);
        *self.last_push.lock().unwrap() = Instant::now();
        // A failure also lands on the bus, where the main loop picks it up.
        let _ = self.src.push_buffer(frame);
    }

    /// Shows a placeholder whenever the phone is not sending.
    fn keep_alive(self, placeholder: gst::Buffer, open: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            while open.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                let idle = self.last_push.lock().unwrap().elapsed();
                if idle > Duration::from_millis(700) {
                    // Repeat it, because an app that joins later needs a new frame.
                    while open.load(Ordering::Relaxed)
                        && self.last_push.lock().unwrap().elapsed() > Duration::from_millis(90)
                    {
                        self.push(&placeholder);
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
    }
}

/// The decoder. NVIDIA's library can crash if it is closed with frames still inside,
/// so this lets it finish them first.
struct Decoder {
    running: Running,
    src: gst_app::AppSrc,
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if self.src.end_of_stream().is_ok()
            && let Some(bus) = self.running.0.bus()
        {
            let ends = [gst::MessageType::Eos, gst::MessageType::Error];
            bus.timed_pop_filtered(gst::ClockTime::from_mseconds(500), &ends);
        }
    }
}

fn placeholder(mode: &Mode) -> Result<gst::Buffer> {
    let caps = raw_caps(mode);
    let p = pipeline(&format!(
        "videotestsrc pattern=black num-buffers=1 \
         ! textoverlay text=\"Open PlugLens on the phone\" font-desc=\"Sans 28\" \
             valignment=center halignment=center \
         ! videoconvert ! {caps} ! appsink name=sink sync=false"
    ))?;
    let sink: gst_app::AppSink = element(&p, "sink");
    let running = Running::start(p)?;
    let sample = sink
        .try_pull_sample(gst::ClockTime::from_seconds(5))
        .ok_or("could not draw the placeholder picture")?;
    drop(running);
    Ok(sample.buffer_owned().ok_or("empty placeholder")?)
}

/// How the phone compresses the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Hevc,
    /// Only the oldest iPhones, which have no HEVC encoder.
    H264,
}

/// How many of the installed decoders turned out not to work on this PC.
static FAILED_HEVC: AtomicUsize = AtomicUsize::new(0);
static FAILED_H264: AtomicUsize = AtomicUsize::new(0);

impl Codec {
    fn of(hello: &Packet) -> Self {
        if hello.flags & FLAG_H264 == 0 {
            Self::Hevc
        } else {
            Self::H264
        }
    }

    /// The name GStreamer uses in its elements.
    fn name(self) -> &'static str {
        match self {
            Self::Hevc => "h265",
            Self::H264 => "h264",
        }
    }

    fn caps(self) -> String {
        format!(
            "video/x-{},stream-format=byte-stream,alignment=au",
            self.name()
        )
    }

    /// The installed ones, best first: NVIDIA, then AMD and Intel, then any processor.
    fn decoders(self) -> impl Iterator<Item = String> {
        let codec = self.name();
        [
            format!("nv{codec}dec max-display-delay=0"),
            format!("va{codec}dec"),
            format!("vaapi{codec}dec"),
            // Decoding several frames at once would add delay.
            format!("avdec_{codec} thread-type=slice"),
        ]
        .into_iter()
        .filter(|text| {
            let name = text.split(' ').next().unwrap_or(text);
            gst::ElementFactory::find(name).is_some()
        })
    }

    fn failed(self) -> &'static AtomicUsize {
        match self {
            Self::Hevc => &FAILED_HEVC,
            Self::H264 => &FAILED_H264,
        }
    }
}

fn decoder(webcam: &Webcam, mode: &Mode, codec: Codec, shared: &Arc<Shared>) -> Result<Decoder> {
    let caps = raw_caps(mode);
    let (video_caps, parse) = (codec.caps(), format!("{}parse", codec.name()));
    let decode = codec
        .decoders()
        .nth(codec.failed().load(Ordering::Relaxed))
        .ok_or("no video decoder works on this PC. Run scripts/setup-system.sh to install one.")?;
    let mut output = "appsink name=sink sync=false max-buffers=1 drop=true".to_owned();
    let has_window = shared.on_change.get().is_some();
    if has_window {
        let [w, h] = PREVIEW_SIZE;
        output = format!(
            "tee name=t t. ! queue max-size-buffers=1 ! {output} \
             t. ! queue leaky=downstream max-size-buffers=1 ! videoscale ! videoconvert \
             ! video/x-raw,format=RGBA,width={w},height={h} \
             ! appsink name=preview sync=false max-buffers=1 drop=true"
        );
    }
    // `block` makes a slow decoder push back on the phone, which then drops frames itself.
    let p = pipeline(&format!(
        "appsrc name=src is-live=true format=time do-timestamp=true block=true \
           max-buffers=4 caps={video_caps} \
         ! {parse} ! {decode} ! videoconvert ! videoflip name=flip \
         ! videobalance name=colour ! videoscale add-borders=true ! videoconvert ! {caps} ! {output}"
    ))?;
    let src = element(&p, "src");
    let sink: gst_app::AppSink = element(&p, "sink");
    let webcam = webcam.clone();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if let Some(buffer) = sample.buffer() {
                    webcam.push(buffer);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    if has_window {
        let preview: gst_app::AppSink = element(&p, "preview");
        let shared = shared.clone();
        preview.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    shared.update(|s| s.preview = sample.buffer_owned());
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
    }
    let running = Running::start(p)?;
    Ok(Decoder { running, src })
}

/// Opens the virtual webcam in one mode and proves that it accepts pictures.
fn open_webcam(mode: &Mode, sink: &str) -> Result<(Running, Webcam, OnDrop)> {
    let (output, webcam) = Webcam::open(sink, mode)?;
    let picture = placeholder(mode)?;
    webcam.push(&picture);
    std::thread::sleep(Duration::from_millis(200));
    check(&output.0).map_err(
        |_| "another app is using the webcam. Turn its camera off for a moment to change the mode.",
    )?;
    let open = Arc::new(AtomicBool::new(true));
    webcam.clone().keep_alive(picture, open.clone());
    Ok((output, webcam, OnDrop(open)))
}

fn control(settings: &Settings) -> Result<Packet> {
    Ok(Packet::new(Kind::Control, 0, serde_json::to_vec(settings)?))
}

/// Clears the flag when dropped, which ends the thread that sends commands.
struct OnDrop(Arc<AtomicBool>);

impl Drop for OnDrop {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Two programs writing to one webcam would mix their pictures.
fn lock() -> Result<std::fs::File> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let file = std::fs::File::create(std::path::Path::new(&folder).join("pluglens.lock"))?;
    file.try_lock()
        .map_err(|_| "PlugLens is already running on this PC. Close the other one first.")?;
    Ok(file)
}

/// Streams until the connection fails; the caller reconnects.
fn stream(
    link: Link,
    webcam: &Webcam,
    output: &gst::Pipeline,
    mode: &Mode,
    shared: &Arc<Shared>,
) -> Result<()> {
    let Link {
        mut reader,
        mut writer,
    } = link;
    let hello = Packet::read_from(&mut reader)?;
    if hello.kind != Kind::Hello {
        return Err("the app did not say hello".into());
    }
    let codec = Codec::of(&hello);
    let decoder = decoder(webcam, mode, codec, shared)?;
    let flip: gst::Element = element(&decoder.running.0, "flip");
    let colour: gst::Element = element(&decoder.running.0, "colour");
    let adjust = move |s: &Settings| {
        flip.set_property_from_str("video-direction", s.direction());
        colour.set_property("brightness", s.brightness.clamp(-1.0, 1.0));
        colour.set_property("contrast", s.contrast.clamp(0.0, 2.0));
        colour.set_property("saturation", s.saturation.clamp(0.0, 2.0));
        colour.set_property("hue", s.hue.clamp(-1.0, 1.0));
    };

    // Settings go first, so the camera starts with the right lens.
    let mut sent = shared.lock().settings.clone();
    adjust(&sent);
    control(&sent)?.write_to(&mut writer)?;
    let acks = hello.flags & FLAG_ACKS != 0;
    let mut start = Packet::new(Kind::Start, 0, Vec::new());
    start.flags = if acks { FLAG_ACKS } else { 0 };
    start.write_to(&mut writer)?;
    let writer = Arc::new(Mutex::new(writer));
    let ack_writer = writer.clone();

    let connected = Arc::new(AtomicBool::new(true));
    let _disconnect = OnDrop(connected.clone());
    let sender = shared.clone();
    std::thread::spawn(move || {
        while connected.load(Ordering::Relaxed) {
            // Polling merges the many small steps of a slider being dragged.
            std::thread::sleep(Duration::from_millis(25));
            let now = sender.lock().settings.clone();
            if now == sent {
                continue;
            }
            if now.mode() != sent.mode() {
                // The reading side reconnects, which sends the new mode first.
                break;
            }
            adjust(&now);
            // If this fails, the reading side sees the broken connection too.
            let Ok(packet) = control(&now) else { break };
            if packet.write_to(&mut *writer.lock().unwrap()).is_err() {
                break;
            }
            sent = now;
        }
    });

    let name = String::from_utf8_lossy(&hello.payload).into_owned();
    let mut started = false;
    let mut last_log = Instant::now();
    let (mut last_time, mut dropped, mut dropped_total) = (None, 0u64, 0u64);
    let (mut since, mut frames, mut bytes) = (Instant::now(), 0u32, 0usize);
    loop {
        let p = Packet::read_from(&mut reader)?;
        if let Err(e) = check(&decoder.running.0) {
            // The next connection tries the next one.
            codec.failed().fetch_add(1, Ordering::Relaxed);
            return Err(e);
        }
        check(output)?;
        if shared.lock().quit {
            return Err("closing".into());
        }
        if shared.lock().settings.mode() != *mode {
            return Err("changing the video mode".into());
        }
        match p.kind {
            Kind::Notice => return Err(String::from_utf8_lossy(&p.payload).into()),
            Kind::Info => {
                let info: Info = serde_json::from_slice(&p.payload)?;
                shared.update(|s| s.info = Some(info));
                continue;
            }
            Kind::Video => {}
            _ => continue,
        }
        if acks {
            // The phone uses these to notice a slow connection before the delay grows.
            Packet::new(Kind::Ack, p.timestamp_us, Vec::new())
                .write_to(&mut *ack_writer.lock().unwrap())?;
        }
        if !started {
            if p.flags & FLAG_KEYFRAME == 0 {
                continue;
            }
            started = true;
            since = Instant::now();
            last_log = since;
            println!("streaming from {name}");
            shared.update(|s| {
                s.streaming = true;
                s.status = name.clone();
            });
        }
        // Capture times show frames lost anywhere: in the camera, the encoder or the link.
        if let Some(before) = last_time.replace(p.timestamp_us) {
            let gap = p.timestamp_us.saturating_sub(before) as f64 * f64::from(mode.fps) / 1e6;
            dropped += (gap.round() as u64).saturating_sub(1);
        }
        frames += 1;
        bytes += p.payload.len();
        decoder
            .src
            .push_buffer(gst::Buffer::from_mut_slice(p.payload))?;
        let t = since.elapsed().as_secs_f64();
        if t >= 2.0 {
            let (fps, mbit) = (f64::from(frames) / t, bytes as f64 * 8.0 / t / 1e6);
            shared.update(|s| (s.fps, s.mbit) = (fps, mbit));
            if last_log.elapsed() > Duration::from_secs(10) {
                last_log = Instant::now();
                dropped_total += dropped;
                let now = match &shared.lock().info {
                    Some(i) => {
                        let mode = i.mode.as_ref();
                        let mode =
                            mode.map_or("?".into(), |m| format!("{} {}", m.resolution, m.fps));
                        format!("{mode} at {:.0} Mbit/s, heat {}", i.bitrate_mbps, i.heat)
                    }
                    None => "no report".into(),
                };
                println!(
                    "{fps:.1} fps, {mbit:.1} Mbit/s, dropped {dropped} (total {dropped_total}), phone: {now}"
                );
                dropped = 0;
            }
            (since, frames, bytes) = (Instant::now(), 0, 0);
        }
    }
}

/// Runs until the program ends; returns early only if it cannot start.
pub fn run(connect: impl Fn() -> Result<Link>, shared: &Arc<Shared>) -> Result<()> {
    gst::init()?;
    let real = !shared.lock().no_webcam;
    let _lock = real.then(lock).transpose()?;
    let sink = if real {
        format!("v4l2sink device={DEVICE}")
    } else {
        "fakesink".into()
    };
    if real && !std::path::Path::new(DEVICE).exists() {
        return Err(
            format!("{DEVICE} is missing. Run scripts/setup-system.sh, then reboot.").into(),
        );
    }
    // The name that Chrome and Discord show; set by scripts/setup-system.sh.
    let name = std::fs::read_to_string("/sys/class/video4linux/video10/name").unwrap_or_default();
    let name = name.trim();
    let mut last = String::new();
    // Says it once, not on every retry.
    let mut report = |message: String, again: bool| {
        shared.update(|s| {
            s.streaming = false;
            s.info = None;
            s.preview = None;
            s.status = message.clone();
        });
        if message != last || again {
            println!("waiting: {message}");
            last = message;
        }
    };
    while !shared.lock().quit {
        let mode = shared.lock().settings.mode();
        let (output, webcam, _open) = match open_webcam(&mode, &sink) {
            Ok(opened) => opened,
            Err(e) => {
                report(explain(&*e), false);
                std::thread::sleep(RETRY);
                continue;
            }
        };
        let ((w, h), fps) = (mode.size(), mode.fps);
        println!("webcam \"{name}\" is ready at {w}x{h}, {fps} fps. Press Ctrl+C to stop.");
        let current = || {
            let s = shared.lock();
            !s.quit && s.settings.mode() == mode
        };
        while current() {
            let began = Instant::now();
            let result = connect().and_then(|link| stream(link, &webcam, &output.0, &mode, shared));
            if let Err(e) = result {
                report(explain(&*e), began.elapsed() > Duration::from_secs(10));
            }
            if let Err(e) = check(&output.0) {
                report(explain(&*e), false);
                break;
            }
            if current() {
                std::thread::sleep(RETRY);
            }
        }
    }
    Ok(())
}

/// Acts as the phone: echoes pings, and sends a test video after `Start`.
pub fn fake_phone(addr: &str, codec: Codec) -> Result<()> {
    gst::init()?;
    let listener = TcpListener::bind(addr)?;
    println!("fake phone on {}", listener.local_addr()?);
    for stream in listener.incoming() {
        if let Err(e) = fake_session(stream?, codec) {
            println!("disconnected: {}", explain(&*e));
        }
    }
    Ok(())
}

fn fake_session(mut s: TcpStream, codec: Codec) -> Result<()> {
    s.set_nodelay(true)?;
    let mut hello = Packet::new(Kind::Hello, 0, b"fake phone".to_vec());
    hello.flags = match codec {
        Codec::Hevc => FLAG_ACKS,
        Codec::H264 => FLAG_ACKS | FLAG_H264,
    };
    hello.write_to(&mut s)?;
    let settings = Arc::new(Mutex::new(Settings::default()));
    loop {
        let mut p = Packet::read_from(&mut s)?;
        match p.kind {
            Kind::Control => *settings.lock().unwrap() = serde_json::from_slice(&p.payload)?,
            Kind::Ping => {
                p.kind = Kind::Pong;
                p.write_to(&mut s)?;
            }
            Kind::Start => {
                let (mut reader, settings) = (s.try_clone()?, settings.clone());
                let latest = settings.clone();
                std::thread::spawn(move || {
                    while let Ok(p) = Packet::read_from(&mut reader) {
                        if let Ok(new) = serde_json::from_slice(&p.payload) {
                            println!("control {}", String::from_utf8_lossy(&p.payload));
                            *settings.lock().unwrap() = new;
                        }
                    }
                });
                return fake_video(&mut s, &latest, codec);
            }
            _ => {}
        }
    }
}

fn fake_info(s: &Settings) -> Info {
    let lens = |id: &str, name: &str| Lens {
        id: id.into(),
        name: name.into(),
    };
    Info {
        lenses: vec![
            lens("ultrawide", "Ultra wide"),
            lens("wide", "Main"),
            lens("tele", "Telephoto"),
            lens("front", "Front"),
        ],
        modes: ["720p", "1080p", "4k"]
            .iter()
            .flat_map(|r| {
                [24, 30, 60].map(|fps| Mode {
                    resolution: (*r).into(),
                    fps,
                })
            })
            .collect(),
        mode: Some(s.mode()),
        stabilizations: ["off", "standard", "cinematic"].map(Into::into).into(),
        can_hdr: true,
        lens: s.lens.clone(),
        max_zoom: 10.0,
        can_focus: s.lens == "wide" || s.lens == "tele",
        can_set_white_balance: true,
        has_torch: s.lens != "front",
        min_iso: 34.0,
        max_iso: 3264.0,
        min_shutter_us: 14.0,
        max_shutter_us: 33_333.0,
        min_bias: -4.0,
        max_bias: 4.0,
        focus: s.focus,
        iso: s.iso,
        shutter_us: s.shutter_us,
        temperature: s.temperature,
        tint: s.tint,
        heat: 0,
        bitrate_mbps: s.bitrate_mbps,
    }
}

fn fake_video(s: &mut TcpStream, settings: &Mutex<Settings>, codec: Codec) -> Result<()> {
    let (mode, bitrate) = {
        let s = settings.lock().unwrap();
        (s.mode(), s.bitrate_mbps * 1000.0)
    };
    let (caps, fps) = (raw_caps(&mode), mode.fps);
    let (name, video_caps) = (codec.name(), codec.caps());
    let encode = if gst::ElementFactory::find(&format!("nv{name}enc")).is_some() {
        format!("videoconvert ! nv{name}enc zerolatency=true bitrate={bitrate:.0} gop-size=60")
    } else {
        format!(
            "{} speed-preset=ultrafast tune=zerolatency bitrate={bitrate:.0} key-int-max=60",
            name.replace('h', "x") + "enc"
        )
    };
    let p = pipeline(&format!(
        "videotestsrc is-live=true pattern=smpte ! {caps},framerate={fps}/1 \
         ! timeoverlay font-desc=\"Sans 40\" ! queue ! {encode} \
         ! {name}parse config-interval=-1 ! {video_caps} ! appsink name=sink sync=false"
    ))?;
    let sink: gst_app::AppSink = element(&p, "sink");
    let running = Running::start(p)?;
    let mut last_info = Instant::now();
    while let Ok(sample) = sink.pull_sample() {
        let buffer = sample.buffer().ok_or("empty sample")?;
        let time = buffer.pts().map_or(0, |t| t.useconds());
        let mut packet = Packet::new(Kind::Video, time, buffer.map_readable()?.to_vec());
        if !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT) {
            packet.flags = FLAG_KEYFRAME;
        }
        packet.write_to(s)?;
        if last_info.elapsed() > Duration::from_millis(400) {
            last_info = Instant::now();
            let info = serde_json::to_vec(&fake_info(&settings.lock().unwrap()))?;
            Packet::new(Kind::Info, 0, info).write_to(s)?;
        }
    }
    check(&running.0)?;
    Err("the test video ended".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(shared: &Shared, what: &str, ready: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !ready(&shared.lock()) {
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Stops the stream when dropped and waits until everything has closed.
    struct Session {
        shared: Arc<Shared>,
        threads: Vec<std::thread::JoinHandle<()>>,
        _one_at_a_time: MutexGuard<'static, ()>,
    }

    impl std::ops::Deref for Session {
        type Target = Shared;
        fn deref(&self) -> &Shared {
            &self.shared
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            self.lock().quit = true;
            for thread in self.threads.drain(..) {
                let _ = thread.join();
            }
        }
    }

    /// Starts a simulated phone and streams from it into nowhere.
    fn start(settings: Settings) -> Session {
        start_with(settings, Codec::Hevc)
    }

    fn start_with(settings: Settings, codec: Codec) -> Session {
        static LOCK: Mutex<()> = Mutex::new(());
        let one_at_a_time = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        gst::init().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let phone = std::thread::spawn(move || {
            let _ = fake_session(listener.accept().unwrap().0, codec);
        });
        let shared = Shared::new(settings);
        let _ = shared.on_change.set(Box::new(|| {}));
        let worker = shared.clone();
        let mode = shared.lock().settings.mode();
        let computer = std::thread::spawn(move || {
            let (output, webcam) = Webcam::open("fakesink", &mode).unwrap();
            let socket = TcpStream::connect(addr).unwrap();
            let link = Link {
                writer: Box::new(socket.try_clone().unwrap()),
                reader: Box::new(socket),
            };
            let error = stream(link, &webcam, &output.0, &mode, &worker).unwrap_err();
            worker.lock().status = format!("failed: {error}");
        });
        Session {
            shared,
            threads: vec![computer, phone],
            _one_at_a_time: one_at_a_time,
        }
    }

    /// Reconnecting closes and reopens the decoder, so it must survive that many times.
    #[test]
    #[ignore = "slow; run it after changing how streams start or stop"]
    fn survives_many_restarts() {
        for i in 0..40 {
            let resolution = ["1080p", "4k", "720p"][i % 3];
            let session = start(Settings {
                resolution: resolution.into(),
                ..Settings::default()
            });
            wait_for(&session, "preview", |s| s.preview.is_some());
        }
    }

    #[test]
    fn an_old_phone_that_sends_h264_works_too() {
        gst::init().unwrap();
        assert!(Codec::H264.decoders().count() > 0, "no H.264 decoder");
        let session = start_with(Settings::default(), Codec::H264);
        wait_for(&session, "preview", |s| s.preview.is_some());
        assert!(session.lock().streaming, "{}", session.lock().status);
    }

    #[test]
    fn a_new_mode_ends_the_stream_so_that_it_restarts() {
        let shared = start(Settings::default());
        wait_for(&shared, "stream", |s| s.streaming);
        shared.lock().settings.resolution = "720p".into();
        wait_for(&shared, "restart", |s| s.status.contains("video mode"));
    }

    /// Needs a real NVIDIA card: cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore = "measures this PC, so it is only useful by hand"]
    fn keeps_up_with_every_mode() {
        for (resolution, fps) in [("1080p", 60), ("4k", 30), ("4k", 60)] {
            let mut settings = Settings {
                resolution: resolution.into(),
                fps,
                contrast: 1.1,
                ..Settings::default()
            };
            settings.bitrate_mbps = settings.mode().good_bitrate();
            let shared = start(settings);
            wait_for(&shared, "stream", |s| s.streaming);
            std::thread::sleep(Duration::from_secs(8));
            let got = shared.lock().fps;
            println!("{resolution} {fps}: {got:.1} fps");
            shared.lock().settings.fps = 1;
            wait_for(&shared, "end", |s| s.status.contains("video mode"));
            assert!(got > f64::from(fps) * 0.97, "{resolution} {fps}: {got:.1}");
        }
    }

    #[test]
    fn a_changed_setting_reaches_the_phone_and_the_preview_keeps_running() {
        let shared = start(Settings {
            iso: 200.0,
            ..Settings::default()
        });
        let iso = |s: &State| s.info.as_ref().map(|i| i.iso);
        wait_for(&shared, "saved setting", |s| iso(s) == Some(200.0));
        wait_for(&shared, "preview", |s| s.preview.is_some());

        for rotate in [90, 180, 270, 0] {
            let next = 300.0 + f64::from(rotate);
            {
                let mut s = shared.lock();
                (s.settings.iso, s.settings.rotate) = (next, rotate);
            }
            wait_for(&shared, "changed setting", |s| iso(s) == Some(next));
            shared.lock().preview = None;
            wait_for(&shared, "preview after rotating", |s| s.preview.is_some());
        }
        assert!(shared.lock().streaming, "{}", shared.lock().status);
    }
}
