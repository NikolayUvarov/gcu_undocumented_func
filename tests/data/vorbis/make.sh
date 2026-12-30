#!/bin/sh
# The Ogg Vorbis corpus of tests/vorbis_host.rs (268-APP-0257), made with FFmpeg 6.1.1's libvorbis (1.3.7) and its own
# experimental Vorbis encoder, in 100 ms pages so that each stream has several. Each NAME.ogg from libvorbis has
# NAME.ref.flac beside it: FFmpeg's own floating-point Vorbis decoder on it, kept to 24 bits. FFmpeg's decoder and
# libvorbis disagree on its own encoder's streams, so ff44s.ogg's reference is libvorbis' decoder, 16 bits.
set -e
F="ffmpeg -hide_banner -loglevel error -y -fflags +bitexact"
P="-page_duration 100000"
# Tones with short noise bursts, which make libvorbis switch to short blocks; the right channel differs from the left.
L="0.4*sin(2*PI*440*t)+0.15*sin(2*PI*2500*t)+if(lt(mod(t\,0.15)\,0.004)\,0.7*(random(0)-0.5)\,0)"
R="0.3*sin(2*PI*660*t+1)+0.1*sin(2*PI*5000*t)+if(lt(mod(t+0.07\,0.15)\,0.003)\,0.6*(random(1)-0.5)\,0)"
S="aevalsrc=exprs='$L|$R'"
M="aevalsrc=exprs='$L'"
C6="aevalsrc=exprs='$L|$R|0.3*sin(2*PI*330*t)|0.2*sin(2*PI*55*t)|0.2*sin(2*PI*880*t)|0.2*sin(2*PI*990*t)'"
$F -f lavfi -i "$S:s=44100:d=0.25" -c:a libvorbis -q:a 3 $P v44s_q3.ogg
$F -f lavfi -i "$S:s=48000:d=0.2" -c:a libvorbis -q:a 10 $P v48s_q10.ogg
$F -f lavfi -i "$M:s=44100:d=0.25" -c:a libvorbis -q:a -1 $P v44m_qm1.ogg
$F -f lavfi -i "$M:s=8000:d=0.5" -c:a libvorbis -q:a 0 $P v8m_q0.ogg
$F -f lavfi -i "$S:s=11025:d=0.4" -c:a libvorbis -q:a 2 $P v11s_q2.ogg
$F -f lavfi -i "$S:s=16000:d=0.3" -c:a libvorbis -b:a 32k $P v16s_32k.ogg
$F -f lavfi -i "$S:s=22050:d=0.3" -c:a libvorbis -q:a 5 $P v22s_q5.ogg
$F -f lavfi -i "$M:s=32000:d=0.25" -c:a libvorbis -q:a 4 $P v32m_q4.ogg
$F -f lavfi -i "$S:s=96000:d=0.15" -c:a libvorbis -q:a 6 $P v96s_q6.ogg
$F -f lavfi -i "$C6:s=48000:d=0.15" -c:a libvorbis -q:a 4 $P v48_51_q4.ogg
for f in v44s_q3 v48s_q10 v44m_qm1 v8m_q0 v11s_q2 v16s_32k v22s_q5 v32m_q4 v96s_q6 v48_51_q4; do
  $F -c:a vorbis -i $f.ogg -c:a flac -sample_fmt s32 -bits_per_raw_sample 24 -compression_level 8 -metadata_header_padding 0 $f.ref.flac
done
$F -f lavfi -i "$S:s=44100:d=0.25" -c:a vorbis -strict -2 $P ff44s.ogg
$F -c:a libvorbis -i ff44s.ogg -c:a flac -sample_fmt s16 -compression_level 8 -metadata_header_padding 0 ff44s.ref.flac
# Comments, and two streams play cannot take: Opus, and FLAC in Ogg.
$F -f lavfi -i "$M:s=22050:d=0.1" -c:a libvorbis -q:a 0 -metadata title="Тон 440" -metadata artist="MIND Core" \
   -metadata album="Album one" tagged.ogg
$F -f lavfi -i "$M:s=48000:d=0.1" -c:a libopus -b:a 24k opus.opus
$F -f lavfi -i "$M:s=8000:d=0.05" -c:a flac -f ogg ogg_flac.oga
# play's QEMU check (268-APP-0257): 1.5 s at 44.1 kHz, 440 Hz on the left at half scale and 660 Hz on the right at a quarter.
$F -f lavfi -i "aevalsrc=exprs='0.5*sin(2*PI*440*t)|0.25*sin(2*PI*660*t)':s=44100:d=1.5" -c:a libvorbis -q:a 4 \
   -metadata title="Тон 440" -metadata artist="MIND Core" play_tone.ogg
