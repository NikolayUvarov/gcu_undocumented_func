#!/bin/sh
# The ALAC corpus of tests/alac_host.rs (268-APP-0267). FFmpeg's encoder makes most of it, from WAV files whose samples'
# MD5, as 32-bit little-endian words in WAV's order of channels, md5.txt holds; make.py writes the rest, and FFmpeg's decoder
# reads its files to the same samples here.
set -e
F="ffmpeg -nostdin -hide_banner -loglevel error -y"
SIG1="aevalsrc=exprs='0.5*sin(2*PI*440*t)+0.1*sin(2*PI*3000*t)+0.004*(random(0)-0.5)'"
SIG2="aevalsrc=exprs='if(lt(t\,0.02)\,0\,0.4*sin(2*PI*440*t)+0.2*sin(2*PI*1234*t)+0.004*(random(0)-0.5))|0.3*sin(2*PI*660*t)+0.006*(random(1)-0.5)'"
rm -f md5.txt
sum() { printf '%s %s\n' "$($F -i "$1" $3 -f s32le - | md5sum | cut -d' ' -f1)" "$2" >> md5.txt; }
# NAME SOURCE WIDTH SAMPLE_FORMAT, then the encoder's options.
encode() {
  name=$1; source=$2; pcm=$3; format=$4; shift 4
  $F -f lavfi -i "$source" -c:a "$pcm" t.wav
  $F -i t.wav -c:a alac -sample_fmt "$format" "$@"
  sum t.wav "$name"
  rm t.wav
}
encode mono16 "$SIG1:s=44100:d=0.2" pcm_s16le s16p mono16.m4a
encode stereo16 "$SIG2:s=48000:d=0.2" pcm_s16le s16p stereo16.m4a
encode stereo16_order30 "$SIG2:s=44100:d=0.1" pcm_s16le s16p -min_prediction_order 30 -max_prediction_order 30 stereo16_order30.m4a
encode stereo24_96k "$SIG2:s=96000:d=0.1" pcm_s24le s32p -bits_per_raw_sample 24 stereo24_96k.m4a
# White noise does not shrink: its packets are kept as they are.
encode noise16 "aevalsrc=exprs='1.99*(random(0)-0.5)|1.99*(random(1)-0.5)':s=32000:d=0.05" pcm_s16le s16p noise16.m4a
# A QuickTime file: its sample description is of version 1, the set-up inside `wave`.
encode quicktime "$SIG2:s=44100:d=0.05" pcm_s16le s16p quicktime.mov
many() { # NAME LAYOUT CHANNELS: a tone of its own in each channel
  tones=$(i=1; while [ $i -le "$3" ]; do printf '%s0.3*sin(2*PI*%d*t)' "$([ $i -gt 1 ] && echo '|')" $((i * 110 + 110)); i=$((i + 1)); done)
  $F -f lavfi -i "aevalsrc=exprs='$tones':s=48000:d=0.03:c=$2" -c:a pcm_s16le t.wav
  $F -i t.wav -c:a alac -sample_fmt s16p "$1.m4a"
  # FFmpeg has the back centre of 6.1 last, WAV before the sides.
  [ "$3" = 7 ] && sum t.wav "$1" '-af channelmap=0|1|2|3|6|4|5:6.1' || sum t.wav "$1"
  rm t.wav
}
many three 3.0 3
many four 4.0 4
many five 5.0 5
many six 5.1 6
many seven '6.1(back)' 7
many eight '7.1(wide)' 8
# Tags and a cover as FFmpeg writes them.
$F -f lavfi -i "color=c=red:s=8x8" -frames:v 1 cover.png
$F -f lavfi -i "$SIG1:s=16000:d=0.05" -i cover.png -map 0 -map 1 -c:a alac -sample_fmt s16p -c:v copy -disposition:v attached_pic \
   -metadata title="Тон 440" -metadata artist="MIND Core" -metadata album="Проба" tagged.m4a
rm cover.png
python3 make.py >> md5.txt
python3 make.py --plain | while read -r want name; do
  got=$($F -i "$name.plain.m4a" -f s32le - | md5sum | cut -d' ' -f1)
  [ "$got" = "$want" ] || { echo "$name: FFmpeg reads other samples"; exit 1; }
  rm "$name.plain.m4a"
done
# play's QEMU check: 1.5 s at 44.1 kHz, 440 Hz on the left at half scale and 660 Hz on the right at a quarter.
$F -f lavfi -i "aevalsrc=exprs='0.5*sin(2*PI*440*t)|0.25*sin(2*PI*660*t)':s=44100:d=1.5" -c:a alac -sample_fmt s16p \
   -metadata title="Тон 440" -metadata artist="MIND Core" play_tone.m4a
