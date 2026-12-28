"""Writes the videos of tests/movie_host.rs (267-APP-0283) with ffmpeg from its own test sources, and beside them what
ffprobe reads of each (`packets.txt`): a line for the file, its frames' rate and its sound, then one for each packet, the
stream's kind, its place in the file, its bytes and its time in microseconds. Run from anywhere: python3
tests/data/video/make.py (made with ffmpeg 6.1.1)."""
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
PICTURE = ["-f", "lavfi", "-i"]
FILES = {
    # Name: the source of the pictures, that of the sound, and the codecs.
    "mono8.avi": ("testsrc=size=64x48:rate=25:duration=0.4", "sine=frequency=440:sample_rate=11025:duration=0.4", ["-c:v", "mjpeg", "-c:a", "pcm_u8"]),
    "ntsc24.avi": ("testsrc=size=80x48:rate=30000/1001:duration=0.5", "sine=frequency=440:sample_rate=48000:duration=0.5", ["-c:v", "mjpeg", "-pix_fmt", "yuvj422p", "-c:a", "pcm_s24le", "-ac", "2"]),
    "silent.avi": ("testsrc=size=48x64:rate=15:duration=0.4", None, ["-c:v", "mjpeg"]),
    "mp3.avi": ("testsrc=size=48x32:rate=10:duration=0.3", "sine=frequency=440:sample_rate=44100:duration=0.3", ["-c:v", "mjpeg", "-c:a", "libmp3lame", "-b:a", "64k"]),
    "six.avi": ("testsrc=size=48x32:rate=10:duration=0.2", "sine=frequency=440:sample_rate=8000:duration=0.2", ["-c:v", "mjpeg", "-c:a", "pcm_s16le", "-ac", "6"]),
    "mpeg4.avi": ("testsrc=size=48x32:rate=10:duration=0.2", None, ["-c:v", "mpeg4"]),
}

lines = []
for name, (pictures, sound, codecs) in FILES.items():
    inputs = [*PICTURE, pictures, *([*PICTURE, sound] if sound else [])]
    subprocess.run(["ffmpeg", "-v", "error", "-y", *inputs, *codecs, "-fflags", "+bitexact", "-flags:v", "+bitexact", "-flags:a", "+bitexact", str(HERE / name)], check=True)
    told = json.loads(subprocess.run(["ffprobe", "-v", "error", "-show_streams", "-show_packets", "-of", "json", str(HERE / name)], check=True, capture_output=True).stdout)
    video = next(s for s in told["streams"] if s["codec_type"] == "video")
    audio = next((s for s in told["streams"] if s["codec_type"] == "audio"), None)
    lines.append(f"file {name} {video['codec_name']} {video['width']} {video['height']} {video['r_frame_rate']} " + (f"{audio['codec_name']} {audio['sample_rate']} {audio['channels']}" if audio else "none"))
    for packet in told["packets"]:
        lines.append(f"{packet['codec_type']} {packet['pos']} {packet['size']} {round(float(packet['pts_time']) * 1e6)}")
(HERE / "packets.txt").write_text("\n".join(lines) + "\n")
