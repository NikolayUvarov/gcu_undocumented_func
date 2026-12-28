#!/bin/sh
# The MP3 corpus of tests/mp3_host.rs (268-APP-0256), made with FFmpeg 6.1.1's LAME and shine encoders. Each NAME.mp3
# has NAME.ref.flac beside it: FFmpeg's own floating-point decoder (mp3float) on it, kept to 24 bits, with the gapless
# trim FFmpeg reads from the stream's Info tag.
set -e
F="ffmpeg -hide_banner -loglevel error -y -fflags +bitexact"
# Tones with short noise bursts, which make LAME switch to short blocks; the right channel differs from the left.
L="0.4*sin(2*PI*440*t)+0.15*sin(2*PI*2500*t)+if(lt(mod(t\,0.15)\,0.004)\,0.7*(random(0)-0.5)\,0)"
R="0.3*sin(2*PI*660*t+1)+0.1*sin(2*PI*5000*t)+if(lt(mod(t+0.07\,0.15)\,0.003)\,0.6*(random(1)-0.5)\,0)"
S="aevalsrc=exprs='$L|$R'"
M="aevalsrc=exprs='$L'"
$F -f lavfi -i "$S:s=44100:d=0.25" -c:a libmp3lame -b:a 128k m1_44k_joint_128.mp3
$F -f lavfi -i "$S:s=48000:d=0.25" -c:a libmp3lame -q:a 2 -joint_stereo 0 m1_48k_stereo_vbr.mp3
$F -f lavfi -i "$M:s=32000:d=0.25" -c:a libmp3lame -b:a 64k m1_32k_mono_64.mp3
$F -f lavfi -i "$S:s=44100:d=0.25" -c:a libshine -b:a 128k shine_44k_stereo_128.mp3
$F -f lavfi -i "$S:s=22050:d=0.4" -c:a libmp3lame -b:a 64k m2_22k_joint_64.mp3
$F -f lavfi -i "$M:s=24000:d=0.4" -c:a libmp3lame -q:a 4 m2_24k_mono_vbr.mp3
$F -f lavfi -i "$S:s=16000:d=0.4" -c:a libmp3lame -b:a 32k -joint_stereo 0 m2_16k_stereo_32.mp3
$F -f lavfi -i "$M:s=8000:d=0.5" -c:a libmp3lame -b:a 16k m25_8k_mono_16.mp3
$F -f lavfi -i "$S:s=11025:d=0.5" -c:a libmp3lame -b:a 32k m25_11k_joint_32.mp3
$F -f lavfi -i "$S:s=12000:d=0.5" -c:a libmp3lame -q:a 6 -joint_stereo 0 m25_12k_stereo_vbr.mp3
for f in m1_44k_joint_128 m1_48k_stereo_vbr m1_32k_mono_64 shine_44k_stereo_128 m2_22k_joint_64 m2_24k_mono_vbr m2_16k_stereo_32 \
         m25_8k_mono_16 m25_11k_joint_32 m25_12k_stereo_vbr; do
  $F -c:a mp3float -i $f.mp3 -c:a flac -sample_fmt s32 -bits_per_raw_sample 24 -compression_level 8 -metadata_header_padding 0 $f.ref.flac
done
# Every frame's main data in the frame itself: the test makes a CRC-protected copy of it.
$F -f lavfi -i "$S:s=44100:d=0.25" -c:a libmp3lame -b:a 128k -reservoir 0 -write_xing 0 m1_44k_noreservoir.mp3
# Tags: ID3v2.3 with UTF-16 text and an ID3v1 tag after the frames; ID3v2.4 with UTF-8 text.
$F -f lavfi -i "$M:s=22050:d=0.1" -c:a libmp3lame -b:a 32k -id3v2_version 3 -write_id3v1 1 -metadata title="Тон 440" \
   -metadata artist="MIND Core" -metadata album="Album one" tagged_v23.mp3
$F -f lavfi -i "$M:s=22050:d=0.1" -c:a libmp3lame -b:a 32k -id3v2_version 4 -metadata title="Тон 440" -metadata artist="MIND Core" tagged_v24.mp3
# Layer II, which is refused.
$F -f lavfi -i "$M:s=32000:d=0.1" -c:a mp2 -b:a 64k layer2.mp2
# play's QEMU check (268-APP-0256): 1.5 s at 44.1 kHz, 440 Hz on the left at half scale and 660 Hz on the right at a quarter.
$F -f lavfi -i "aevalsrc=exprs='0.5*sin(2*PI*440*t)|0.25*sin(2*PI*660*t)':s=44100:d=1.5" -c:a libmp3lame -b:a 128k \
   -metadata title="Тон 440" -metadata artist="MIND Core" play_tone.mp3
