// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use anyhow::{Context, Result, anyhow};
use futures_channel::mpsc::UnboundedSender;
use pipewire as pw;
use pw::core::CoreRc;
use pw::link::Link;
use pw::metadata::{Metadata, MetadataListener};
use pw::node::Node;
use pw::properties::properties;
use pw::registry::{GlobalObject, RegistryRc};
use pw::spa;
use pw::spa::utils::dict::DictRef;
use pw::stream::{StreamBox, StreamFlags, StreamListener};
use pw::types::ObjectType;
use rtrb::{Consumer, RingBuffer};

use super::clip::{CHANNELS, RATE};
use super::effects::{Effect, Processor};
use super::mixer::Mixer;
use super::replay::Replay;
use super::{Command, Mics, Source};

const NAME: &str = "voicenote";
const TO_MIC: &str = "voicenote-to-mic";
const MIC_IN: &str = "voicenote-mic-in";
const MIC_QUEUE: usize = MAX_FRAMES * CHANNELS * 4;
const STRIDE: usize = CHANNELS * size_of::<f32>();
const MAX_FRAMES: usize = 8192;

// pipewire objects aren't Send, so everything pipewire lives on its own
// thread and the rest of the app only ever talks to it through queues.
enum Control {
    UseMic(Option<String>),
    UseEffects(bool),
    Quit,
}

pub struct Backend {
    control: pw::channel::Sender<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Backend {
    pub fn start(
        to_mic: Consumer<Command>,
        monitor: Consumer<Command>,
        mic: Option<String>,
        mics: UnboundedSender<Mics>,
        replay: Arc<Replay>,
        effects: Consumer<Effect>,
    ) -> Result<Self> {
        let (ready, ready_rx) = mpsc::channel();
        let (control, control_rx) = pw::channel::channel();
        let thread = thread::Builder::new()
            .name("pipewire".into())
            .spawn(move || {
                if let Err(error) = run(
                    to_mic,
                    monitor,
                    effects,
                    replay,
                    Graph::new(mic, mics),
                    control_rx,
                    &ready,
                ) {
                    let _ = ready.send(Err(error));
                }
            })?;
        ready_rx
            .recv()
            .map_err(|_| anyhow!("pipewire thread died"))??;
        Ok(Self {
            control,
            thread: Some(thread),
        })
    }

    pub fn use_mic(&self, name: Option<String>) {
        let _ = self.control.send(Control::UseMic(name));
    }

    pub fn use_effects(&self, on: bool) {
        let _ = self.control.send(Control::UseEffects(on));
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    to_mic: Consumer<Command>,
    monitor: Consumer<Command>,
    effects: Consumer<Effect>,
    replay: Arc<Replay>,
    graph: Graph,
    control: pw::channel::Receiver<Control>,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context
        .connect_rc(None)
        .context("can't connect to pipewire")?;

    let _virtual_mic: Node = core.create_object(
        "adapter",
        &properties! {
            "factory.name" => "support.null-audio-sink",
            "node.name" => NAME,
            "node.description" => NAME,
            "media.class" => "Audio/Source/Virtual",
            "audio.channels" => "2",
            "audio.position" => "[ FL FR ]",
            "object.linger" => "false",
        },
    )?;

    let graph = Rc::new(RefCell::new(graph));
    let registry = core.get_registry_rc()?;
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let graph = graph.clone();
            let core = core.clone();
            let registry = registry.clone();
            move |global| added(&graph, &core, &registry, global)
        })
        .global_remove({
            let graph = graph.clone();
            let core = core.clone();
            move |id| {
                let mut graph = graph.borrow_mut();
                graph.nodes.remove(&id);
                graph.ports.retain(|port| port.id != id);
                graph.relink(&core);
            }
        })
        .register();

    let (mut mic_in, mic_out) = RingBuffer::new(MIC_QUEUE);
    let voice = MicIn {
        input: mic_out,
        effects,
        processor: Processor::new(),
        scratch: vec![0.0; MAX_FRAMES * CHANNELS],
    };
    let _to_mic = stream(&core, TO_MIC, false, to_mic, Some(voice))?;
    let _monitor = stream(&core, "voicenote-monitor", true, monitor, None)?;
    let _replay = capture(&core, "voicenote-replay", true, move |samples| {
        replay.write(samples)
    })?;
    let _mic_in = capture(&core, MIC_IN, false, move |samples| {
        for &sample in samples {
            let _ = mic_in.push(sample);
        }
    })?;

    let _control = control.attach(main_loop.loop_(), {
        let main_loop = main_loop.clone();
        let core = core.clone();
        move |control| match control {
            Control::UseMic(name) => {
                let mut graph = graph.borrow_mut();
                graph.chosen_mic = name;
                graph.relink(&core);
            }
            Control::UseEffects(on) => {
                let mut graph = graph.borrow_mut();
                graph.effects = on;
                graph.relink(&core);
            }
            Control::Quit => main_loop.quit(),
        }
    });
    let _ = ready.send(Ok(()));
    main_loop.run();
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
struct Port {
    id: u32,
    node: u32,
    output: bool,
    channel: String,
}

struct NodeInfo {
    name: String,
    description: String,
    source: bool,
}

struct Graph {
    nodes: HashMap<u32, NodeInfo>,
    ports: Vec<Port>,
    default_source: Option<String>,
    chosen_mic: Option<String>,
    effects: bool,
    links: Vec<((Port, Port), Link)>,
    metadata: Option<(Metadata, MetadataListener)>,
    mics: UnboundedSender<Mics>,
    reported: Mics,
}

impl Graph {
    fn new(chosen_mic: Option<String>, mics: UnboundedSender<Mics>) -> Self {
        Self {
            nodes: HashMap::new(),
            ports: Vec::new(),
            default_source: None,
            chosen_mic,
            effects: false,
            links: Vec::new(),
            metadata: None,
            mics,
            reported: Mics::default(),
        }
    }

    fn node(&self, name: &str) -> Option<u32> {
        self.nodes
            .iter()
            .find(|(_, node)| node.name == name)
            .map(|(&id, _)| id)
    }

    // a mic the user picked wins while it's plugged in. otherwise the system
    // default is used, so unplugging the picked mic never leaves you silent.
    fn mic(&self) -> Option<u32> {
        let virtual_mic = self.node(NAME);
        self.chosen_mic
            .iter()
            .chain(&self.default_source)
            .find_map(|name| self.node(name))
            .filter(|&mic| Some(mic) != virtual_mic)
    }

    // the session manager won't route a playback stream into a source, so the
    // to mic stream is linked here the same way as the real mic.
    // with an effect on, the real mic goes to voicenote's own capture stream
    // instead, and comes back processed through the to mic stream.
    fn wanted_links(&self) -> Vec<(Port, Port)> {
        let Some(virtual_mic) = self.node(NAME) else {
            return Vec::new();
        };
        let mic_target = if self.effects {
            self.node(MIC_IN)
        } else {
            Some(virtual_mic)
        };
        let mic = self.mic().zip(mic_target);
        let to_mic = self.node(TO_MIC).map(|node| (node, virtual_mic));
        [mic, to_mic]
            .into_iter()
            .flatten()
            .flat_map(|(from, to)| links(&self.ports, from, to))
            .collect()
    }

    // the real mic is linked straight into the virtual mic inside the graph,
    // so the app never touches the voice path and adds no latency to it.
    fn relink(&mut self, core: &CoreRc) {
        let wanted = self.wanted_links();
        let (kept, stale): (Vec<_>, Vec<_>) = mem::take(&mut self.links)
            .into_iter()
            .partition(|(pair, _)| wanted.contains(pair));
        for (_, link) in stale {
            let _ = core.destroy_object(link);
        }
        self.links = kept;
        for pair in wanted {
            if self.links.iter().any(|(linked, _)| *linked == pair) {
                continue;
            }
            if let Ok(link) = create_link(core, &pair) {
                self.links.push((pair, link));
            }
        }
        self.report();
    }

    fn report(&mut self) {
        let mut sources: Vec<Source> = self
            .nodes
            .values()
            .filter(|node| node.source && node.name != NAME)
            .map(|node| Source {
                name: node.name.clone(),
                description: node.description.clone(),
            })
            .collect();
        sources.sort_by(|a, b| a.description.cmp(&b.description));
        let mics = Mics {
            sources,
            default: self.default_source.clone(),
        };
        if mics != self.reported {
            self.reported = mics.clone();
            let _ = self.mics.unbounded_send(mics);
        }
    }
}

fn create_link(core: &CoreRc, (output, input): &(Port, Port)) -> Result<Link> {
    let link = core.create_object(
        "link-factory",
        &properties! {
            "link.output.node" => output.node.to_string(),
            "link.output.port" => output.id.to_string(),
            "link.input.node" => input.node.to_string(),
            "link.input.port" => input.id.to_string(),
            "object.linger" => "false",
        },
    )?;
    Ok(link)
}

fn added(
    shared: &Rc<RefCell<Graph>>,
    core: &CoreRc,
    registry: &RegistryRc,
    global: &GlobalObject<&DictRef>,
) {
    let Some(props) = global.props else {
        return;
    };
    let mut graph = shared.borrow_mut();
    match global.type_ {
        ObjectType::Node => {
            if let Some(name) = props.get("node.name") {
                let description = props
                    .get("node.description")
                    .or(props.get("node.nick"))
                    .unwrap_or(name);
                let node = NodeInfo {
                    name: name.to_owned(),
                    description: description.to_owned(),
                    source: props
                        .get("media.class")
                        .is_some_and(|class| class.starts_with("Audio/Source")),
                };
                graph.nodes.insert(global.id, node);
            }
        }
        ObjectType::Port if props.get("port.monitor") != Some("true") => {
            let node = props.get("node.id").and_then(|id| id.parse().ok());
            let channel = props.get("audio.channel");
            if let (Some(node), Some(channel)) = (node, channel) {
                graph.ports.push(Port {
                    id: global.id,
                    node,
                    output: props.get("port.direction") == Some("out"),
                    channel: channel.to_owned(),
                });
            }
        }
        ObjectType::Metadata if props.get("metadata.name") == Some("default") => {
            let Ok(metadata) = registry.bind::<Metadata, _>(global) else {
                return;
            };
            let listener = metadata
                .add_listener_local()
                .property({
                    let shared = Rc::downgrade(shared);
                    let core = core.clone();
                    move |_, key, _, value| {
                        if key == Some("default.audio.source")
                            && let Some(shared) = shared.upgrade()
                        {
                            let mut graph = shared.borrow_mut();
                            graph.default_source = value.and_then(json_name).map(str::to_owned);
                            graph.relink(&core);
                        }
                        0
                    }
                })
                .register();
            graph.metadata = Some((metadata, listener));
            return;
        }
        _ => return,
    }
    graph.relink(core);
}

// each input channel takes the output port with the same channel, and a mono
// output feeds both.
fn links(ports: &[Port], from: u32, to: u32) -> Vec<(Port, Port)> {
    let outputs: Vec<&Port> = ports
        .iter()
        .filter(|port| port.node == from && port.output)
        .collect();
    ports
        .iter()
        .filter(|port| port.node == to && !port.output)
        .filter_map(|input| {
            let output = outputs
                .iter()
                .find(|output| output.channel == input.channel)
                .or(outputs.first())?;
            Some(((*output).clone(), input.clone()))
        })
        .collect()
}

// default node metadata looks like {"name":"alsa_input.usb-..."}.
fn json_name(value: &str) -> Option<&str> {
    let rest = &value[value.find("\"name\"")? + "\"name\"".len()..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(&rest[..rest.find('"')?])
}

struct StreamState {
    mixer: Mixer,
    commands: Consumer<Command>,
    scratch: Vec<f32>,
    voice: Option<MicIn>,
}

// the mic's samples while an effect is on, and the effect to put on them.
struct MicIn {
    input: Consumer<f32>,
    effects: Consumer<Effect>,
    processor: Processor,
    scratch: Vec<f32>,
}

impl MicIn {
    // runs on the realtime thread like the mixer. when capture runs ahead of
    // playback the oldest samples are dropped, so the delay stays at about
    // one block.
    fn mix_into(&mut self, out: &mut [f32]) {
        while let Ok(effect) = self.effects.pop() {
            self.processor.set(effect);
        }
        let extra = self.input.slots().saturating_sub(out.len() * 2);
        if let Ok(chunk) = self.input.read_chunk(extra) {
            chunk.commit_all();
        }
        if !self.processor.is_on() {
            return;
        }
        let voice = &mut self.scratch[..out.len()];
        for sample in voice.iter_mut() {
            *sample = self.input.pop().unwrap_or(0.0);
        }
        self.processor.process(voice);
        for (out, sample) in out.iter_mut().zip(voice.iter()) {
            *out = (*out + sample).clamp(-1.0, 1.0);
        }
    }
}

fn stream<'c>(
    core: &'c CoreRc,
    name: &str,
    autoconnect: bool,
    commands: Consumer<Command>,
    voice: Option<MicIn>,
) -> Result<(StreamBox<'c>, StreamListener<StreamState>)> {
    let props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::NODE_NAME => name,
        *pw::keys::APP_NAME => NAME,
    };
    let stream = StreamBox::new(core, name, props)?;
    let state = StreamState {
        mixer: Mixer::new(),
        commands,
        scratch: vec![0.0; MAX_FRAMES * CHANNELS],
        voice,
    };
    let listener = stream
        .add_local_listener_with_user_data(state)
        .process(process)
        .register()?;

    let format = format()?;
    let mut params = [spa::pod::Pod::from_bytes(&format).context("bad format pod")?];
    let mut flags = StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS;
    if autoconnect {
        flags |= StreamFlags::AUTOCONNECT;
    }
    stream.connect(spa::utils::Direction::Output, None, flags, &mut params)?;
    Ok((stream, listener))
}

// every stream speaks the graph's rate in stereo f32, so nothing converts.
fn format() -> Result<Vec<u8>> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(CHANNELS as u32);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
    position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    info.set_position(position);
    let format = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        }),
    )?
    .0
    .into_inner();
    Ok(format)
}

struct CaptureState<F> {
    sink: F,
    scratch: Vec<f32>,
}

// records what plays on the default output, which is the desktop audio the
// replay keeps. the mic never goes through here.
fn capture<'c, F: FnMut(&[f32]) + 'static>(
    core: &'c CoreRc,
    name: &str,
    output_monitor: bool,
    sink: F,
) -> Result<(StreamBox<'c>, StreamListener<CaptureState<F>>)> {
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::NODE_NAME => name,
        *pw::keys::APP_NAME => NAME,
    };
    if output_monitor {
        props.insert("stream.capture.sink", "true");
    }
    let stream = StreamBox::new(core, name, props)?;
    let state = CaptureState {
        sink,
        scratch: vec![0.0; MAX_FRAMES * CHANNELS],
    };
    let listener = stream
        .add_local_listener_with_user_data(state)
        .process(capture_process)
        .register()?;
    let format = format()?;
    let mut params = [spa::pod::Pod::from_bytes(&format).context("bad format pod")?];
    let mut flags = StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS;
    if output_monitor {
        flags |= StreamFlags::AUTOCONNECT;
    }
    stream.connect(spa::utils::Direction::Input, None, flags, &mut params)?;
    Ok((stream, listener))
}

// runs on the realtime thread like process below.
fn capture_process<F: FnMut(&[f32])>(stream: &pw::stream::Stream, state: &mut CaptureState<F>) {
    let Some(mut buffer) = stream.dequeue_buffer() else {
        return;
    };
    let data = &mut buffer.datas_mut()[0];
    let size = data.chunk().size() as usize;
    let Some(bytes) = data.data() else {
        return;
    };
    let (frames, _) = bytes[..size.min(bytes.len())].as_chunks::<4>();
    let samples = &mut state.scratch[..frames.len().min(MAX_FRAMES * CHANNELS)];
    for (sample, bytes) in samples.iter_mut().zip(frames) {
        *sample = f32::from_le_bytes(*bytes);
    }
    (state.sink)(samples);
}

// runs on the realtime thread. see the mixer for what that rules out.
fn process(stream: &pw::stream::Stream, state: &mut StreamState) {
    while let Ok(command) = state.commands.pop() {
        state.mixer.apply(command);
    }
    let Some(mut buffer) = stream.dequeue_buffer() else {
        return;
    };
    let requested = buffer.requested() as usize;
    let data = &mut buffer.datas_mut()[0];
    let Some(bytes) = data.data() else {
        return;
    };
    let mut frames = (bytes.len() / STRIDE).min(MAX_FRAMES);
    if requested > 0 {
        frames = frames.min(requested);
    }
    let out = &mut state.scratch[..frames * CHANNELS];
    state.mixer.mix(out);
    if let Some(voice) = &mut state.voice {
        voice.mix_into(out);
    }
    for (bytes, sample) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(out.iter()) {
        *bytes = sample.to_le_bytes();
    }
    let chunk = data.chunk_mut();
    *chunk.offset_mut() = 0;
    *chunk.stride_mut() = STRIDE as i32;
    *chunk.size_mut() = (frames * STRIDE) as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(id: u32, node: u32, output: bool, channel: &str) -> Port {
        Port {
            id,
            node,
            output,
            channel: channel.to_owned(),
        }
    }

    fn graph(nodes: &[(u32, &str)]) -> Graph {
        let mut graph = Graph::new(None, futures_channel::mpsc::unbounded().0);
        for &(id, name) in nodes {
            let node = NodeInfo {
                name: name.to_owned(),
                description: name.to_owned(),
                source: true,
            };
            graph.nodes.insert(id, node);
        }
        graph
    }

    fn pairs(links: Vec<(Port, Port)>) -> Vec<(u32, u32)> {
        links
            .iter()
            .map(|(output, input)| (output.id, input.id))
            .collect()
    }

    #[test]
    fn stereo_mic_links_by_channel() {
        let ports = [
            port(1, 10, true, "FR"),
            port(2, 10, true, "FL"),
            port(3, 20, false, "FL"),
            port(4, 20, false, "FR"),
            port(5, 20, true, "FL"),
        ];
        assert_eq!(pairs(links(&ports, 10, 20)), [(2, 3), (1, 4)]);
    }

    #[test]
    fn mono_mic_feeds_both_channels() {
        let ports = [
            port(1, 10, true, "MONO"),
            port(3, 20, false, "FL"),
            port(4, 20, false, "FR"),
        ];
        assert_eq!(pairs(links(&ports, 10, 20)), [(1, 3), (1, 4)]);
    }

    #[test]
    fn missing_mic_links_nothing() {
        let ports = [port(3, 20, false, "FL"), port(4, 20, false, "FR")];
        assert!(links(&ports, 10, 20).is_empty());
    }

    #[test]
    fn virtual_mic_as_default_source_links_nothing() {
        let mut graph = graph(&[(20, NAME)]);
        graph.ports = vec![port(3, 20, false, "FL"), port(5, 20, true, "FL")];
        graph.default_source = Some(NAME.to_owned());
        assert!(graph.wanted_links().is_empty());
    }

    #[test]
    fn links_mic_and_to_mic_stream_into_virtual_mic() {
        let mut graph = graph(&[(10, "mic"), (20, NAME), (30, TO_MIC)]);
        graph.ports = vec![
            port(1, 10, true, "MONO"),
            port(3, 20, false, "FL"),
            port(4, 20, false, "FR"),
            port(5, 30, true, "FL"),
            port(6, 30, true, "FR"),
        ];
        graph.default_source = Some("mic".to_owned());
        assert_eq!(
            pairs(graph.wanted_links()),
            [(1, 3), (1, 4), (5, 3), (6, 4)]
        );
    }

    #[test]
    fn effects_route_mic_through_voicenote() {
        let mut graph = graph(&[(10, "mic"), (20, NAME), (30, TO_MIC), (40, MIC_IN)]);
        graph.ports = vec![
            port(1, 10, true, "MONO"),
            port(3, 20, false, "FL"),
            port(4, 20, false, "FR"),
            port(5, 30, true, "FL"),
            port(6, 30, true, "FR"),
            port(7, 40, false, "FL"),
            port(8, 40, false, "FR"),
        ];
        graph.default_source = Some("mic".to_owned());
        graph.effects = true;
        assert_eq!(
            pairs(graph.wanted_links()),
            [(1, 7), (1, 8), (5, 3), (6, 4)]
        );
    }

    #[test]
    fn reads_default_node_name() {
        assert_eq!(
            json_name(r#"{"name":"alsa_input.usb"}"#),
            Some("alsa_input.usb")
        );
        assert_eq!(json_name(r#"{ "name": "a b" }"#), Some("a b"));
        assert_eq!(json_name("{}"), None);
    }
}
