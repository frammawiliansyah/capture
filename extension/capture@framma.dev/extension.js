import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import {loadInterfaceXML} from 'resource:///org/gnome/shell/misc/fileUtils.js';

Gio._promisify(Shell.Screenshot.prototype, 'screenshot', 'screenshot_finish');

// The recorder GNOME's own screenshot tool uses.
const ScreencastProxy = Gio.DBusProxy.makeProxyWrapper(
    loadInterfaceXML('org.gnome.Shell.Screencast'));

const SYSTEM_AUDIO = 'pulsesrc device=@DEFAULT_MONITOR@ provide-clock=false';
const MICROPHONE = 'pulsesrc device=@DEFAULT_SOURCE@ provide-clock=false';

// GNOME's recorder has no audio, so a recording with sound needs its own pipeline.
function audioPipeline(audio) {
    const video = 'videoconvert chroma-mode=none dither=none matrix-mode=output-only n-threads=%T ! ' +
        'queue ! vp8enc cpu-used=16 max-quantizer=17 deadline=1 keyframe-mode=disabled ' +
        'threads=%T static-threshold=1000 buffer-size=20000 ! queue ! mux.';
    const source = s => `${s} ! audioconvert ! audioresample ! audio/x-raw,channels=2 ! queue`;
    const encode = 'audioconvert ! opusenc ! queue ! mux.';
    const sound = audio === 'both'
        ? `${source(SYSTEM_AUDIO)} ! mix. ${source(MICROPHONE)} ! mix. audiomixer name=mix ! ${encode}`
        : `${source(audio === 'mic' ? MICROPHONE : SYSTEM_AUDIO)} ! ${encode}`;
    return `${video} ${sound} webmmux name=mux`;
}

const OBJECT_PATH = '/dev/framma/Capture';
const IFACE = `
<node>
  <interface name="dev.framma.Capture.Shell">
    <method name="Screenshot"><arg type="s" direction="out" name="path"/></method>
    <method name="ShowThumbnail"><arg type="s" direction="in" name="path"/></method>
    <method name="Dismiss"/>
    <method name="StartRecording">
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="i" direction="in" name="width"/>
      <arg type="i" direction="in" name="height"/>
      <arg type="s" direction="in" name="audio"/>
    </method>
    <method name="StopRecording"><arg type="b" direction="out" name="wasRecording"/></method>
  </interface>
</node>`;

const MAX_WIDTH = 240;
const MAX_HEIGHT = 160;
const MARGIN = 24;
const TIMEOUT_SECONDS = 6;

export default class CaptureExtension extends Extension {
    enable() {
        this._binary = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'capture']);
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);
    }

    disable() {
        // Also reached when the screen locks, so a recording never outlives it.
        if (this._recording?.path)
            this._stopRecording().catch(logError);
        else
            this._endRecording(); // cancels a recording that is still starting
        this._dismiss();
        this._dbus.unexport();
        this._dbus = null;
    }

    // Screen capture without a prompt is sensitive, so only the installed
    // Capture binary may call in. A process that can replace that binary
    // already has full control of the account.
    _authorized(invocation) {
        try {
            const reply = Gio.DBus.session.call_sync(
                'org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                'GetConnectionUnixProcessID',
                new GLib.Variant('(s)', [invocation.get_sender()]),
                null, Gio.DBusCallFlags.NONE, -1, null);
            const [pid] = reply.deepUnpack();
            if (GLib.file_read_link(`/proc/${pid}/exe`) === this._binary)
                return true;
        } catch (e) {
            logError(e, 'Capture: cannot identify caller');
        }
        invocation.return_dbus_error('org.freedesktop.DBus.Error.AccessDenied', 'Not allowed');
        return false;
    }

    async ScreenshotAsync(_params, invocation) {
        if (!this._authorized(invocation))
            return;
        try {
            // The shell picks the path, so callers cannot make it overwrite files.
            const path = GLib.build_filenamev(
                [GLib.get_user_runtime_dir(), `capture-${GLib.uuid_string_random()}.png`]);
            const stream = Gio.File.new_for_path(path)
                .create(Gio.FileCreateFlags.PRIVATE, null);
            await new Shell.Screenshot().screenshot(false, stream);
            stream.close(null);
            invocation.return_value(new GLib.Variant('(s)', [path]));
        } catch (e) {
            invocation.return_dbus_error('dev.framma.Capture.Error', e.message);
        }
    }

    DismissAsync(_params, invocation) {
        if (!this._authorized(invocation))
            return;
        this._dismiss();
        invocation.return_value(null);
    }

    ShowThumbnailAsync([path], invocation) {
        if (!this._authorized(invocation))
            return;
        try {
            this._show(path);
            invocation.return_value(null);
        } catch (e) {
            invocation.return_dbus_error('dev.framma.Capture.Error', e.message);
        }
    }

    async StartRecordingAsync([x, y, width, height, audio], invocation) {
        if (!this._authorized(invocation))
            return;
        try {
            await this._startRecording(x, y, width, height, audio);
            invocation.return_value(null);
        } catch (e) {
            this._endRecording();
            invocation.return_dbus_error('dev.framma.Capture.Error', e.message);
        }
    }

    async StopRecordingAsync(_params, invocation) {
        if (!this._authorized(invocation))
            return;
        try {
            const wasRecording = await this._stopRecording();
            invocation.return_value(new GLib.Variant('(b)', [wasRecording]));
        } catch (e) {
            invocation.return_dbus_error('dev.framma.Capture.Error', e.message);
        }
    }

    async _startRecording(x, y, width, height, audio) {
        if (this._recording)
            throw new Error('Already recording');
        this._dismiss();
        const recording = {path: null};
        this._recording = recording;

        this._screencast ??= await this._connectScreencast();
        // The screen may have locked while the recorder was starting.
        if (this._recording !== recording)
            return;
        recording.errorId = this._screencast.connectSignal('Error', (_p, _s, [, message]) => {
            this._endRecording();
            Main.notifyError('Recording stopped', message);
        });

        const videos = GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_VIDEOS) ??
            GLib.get_home_dir();
        const options = {
            'draw-cursor': new GLib.Variant('b', true),
            'framerate': new GLib.Variant('i', 30),
        };
        if (audio !== 'none')
            options['pipeline'] = new GLib.Variant('s', audioPipeline(audio));

        const [success, path] = await this._screencast.ScreencastAreaAsync(
            x, y, width, height,
            GLib.build_filenamev([videos, 'Screencasts', 'Screen Recording %d at %t']),
            options);
        if (!success)
            throw new Error('GNOME could not start the recording');
        if (this._recording !== recording) {
            await this._screencast.StopScreencastAsync();
            return;
        }
        recording.path = path;
        this._showIndicator();
    }

    // Must not block: the recorder calls back into the shell while it starts,
    // so a synchronous proxy deadlocks the desktop until D-Bus times out.
    _connectScreencast() {
        return new Promise((resolve, reject) => {
            new ScreencastProxy(
                Gio.DBus.session, 'org.gnome.Shell.Screencast', '/org/gnome/Shell/Screencast',
                (proxy, error) => error ? reject(error) : resolve(proxy));
        });
    }

    async _stopRecording() {
        const recording = this._recording;
        if (!recording?.path)
            return false;
        let {path} = recording;
        recording.path = null;
        try {
            await this._screencast.StopScreencastAsync();
        } finally {
            this._endRecording();
        }
        // GNOME gives custom pipelines no file extension.
        if (path.endsWith('.undefined')) {
            const webm = path.replace(/undefined$/, 'webm');
            Gio.File.new_for_path(path).move(
                Gio.File.new_for_path(webm), Gio.FileCopyFlags.NONE, null, null);
            path = webm;
        }
        if (this._dbus)
            this._showRecording(path);
        return true;
    }

    _showIndicator() {
        const button = new PanelMenu.Button(0.0, 'Stop recording', true);
        const box = new St.BoxLayout({style_class: 'capture-indicator'});
        const label = new St.Label({text: '00:00', y_align: Clutter.ActorAlign.CENTER});
        box.add_child(new St.Icon({icon_name: 'media-playback-stop-symbolic', style_class: 'system-status-icon'}));
        box.add_child(label);
        button.add_child(box);
        button.connect('button-press-event', () => {
            this._stopRecording().catch(logError);
            return Clutter.EVENT_STOP;
        });
        Main.panel.addToStatusArea('capture-recording', button);
        this._indicator = button;

        const started = GLib.get_monotonic_time();
        this._clock = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 500, () => {
            const seconds = Math.floor((GLib.get_monotonic_time() - started) / 1000000);
            const pad = n => String(n).padStart(2, '0');
            label.text = `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;
            return GLib.SOURCE_CONTINUE;
        });
    }

    _endRecording() {
        if (this._clock) {
            GLib.source_remove(this._clock);
            this._clock = null;
        }
        this._indicator?.destroy();
        this._indicator = null;
        if (this._recording?.errorId)
            this._screencast.disconnectSignal(this._recording.errorId);
        this._recording = null;
    }

    _showRecording(path) {
        const content = new St.BoxLayout({vertical: true, style_class: 'capture-video'});
        content.add_child(new St.Icon({icon_name: 'video-x-generic-symbolic', style_class: 'capture-video-icon'}));
        content.add_child(new St.Label({text: 'Recording saved', x_align: Clutter.ActorAlign.CENTER}));
        this._present(content, () => Gio.AppInfo.launch_default_for_uri(
            Gio.File.new_for_path(path).get_uri(), global.create_app_launch_context(0, -1)));
    }

    _show(path) {
        const image = St.TextureCache.get_default().load_file_async(
            Gio.File.new_for_path(path), MAX_WIDTH, MAX_HEIGHT, 1, 1.0);
        this._present(image, () =>
            Gio.Subprocess.new([this._binary, 'edit', path], Gio.SubprocessFlags.NONE));
    }

    _present(content, activate) {
        this._dismiss();
        const open = new St.Button({style_class: 'capture-card', child: content, reactive: true, track_hover: true});
        open.connect('clicked', () => {
            this._dismiss();
            activate();
        });

        const close = new St.Button({
            style_class: 'capture-close',
            child: new St.Icon({icon_name: 'window-close-symbolic', style_class: 'capture-close-icon'}),
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.START,
        });
        close.connect('clicked', () => this._dismiss());

        const box = new St.Widget({layout_manager: new Clutter.BinLayout(), reactive: true, track_hover: true});
        box.add_child(open);
        box.add_child(close);
        this._thumbnail = box;
        Main.layoutManager.addTopChrome(box);

        // Keep it pinned to the bottom right corner as the image finishes loading.
        const place = () => {
            const area = Main.layoutManager.getWorkAreaForMonitor(Main.layoutManager.primaryIndex);
            box.set_position(
                area.x + area.width - box.width - MARGIN,
                area.y + area.height - box.height - MARGIN);
        };
        box.connect('notify::width', place);
        box.connect('notify::height', place);
        place();

        box.translation_x = MAX_WIDTH + MARGIN;
        box.ease({translation_x: 0, duration: 220, mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
        this._arm();
    }

    _arm() {
        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, TIMEOUT_SECONDS, () => {
            // Stay while the pointer is over it.
            if (this._thumbnail?.hover)
                return GLib.SOURCE_CONTINUE;
            this._timer = null;
            this._dismiss();
            return GLib.SOURCE_REMOVE;
        });
    }

    _dismiss() {
        if (this._timer) {
            GLib.source_remove(this._timer);
            this._timer = null;
        }
        this._thumbnail?.destroy();
        this._thumbnail = null;
    }
}
