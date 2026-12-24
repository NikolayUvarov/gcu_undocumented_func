#!/bin/sh
# The Ogg Opus corpus of tests/opus_host.rs (268-APP-0258), made with FFmpeg 6.1.1's libopus (1.4), in 100 ms pages.
# Each NAME.opus has NAME.ref.flac beside it: libopus' decoder on it through FFmpeg, 16 bits, trimmed as FFmpeg trims.
# The signals stay below full scale, so that the reference's float decoder never clips.
set -e
F="ffmpeg -hide_banner -loglevel error -y -fflags +bitexact"
P="-page_duration 100000"
L="0.25*sin(2*PI*440*t)+0.1*sin(2*PI*2500*t)+if(lt(mod(t\,0.15)\,0.004)\,0.45*(random(0)-0.5)\,0)"
R="0.2*sin(2*PI*660*t+1)+0.07*sin(2*PI*5000*t)+if(lt(mod(t+0.07\,0.15)\,0.003)\,0.4*(random(1)-0.5)\,0)"
# A voice-like buzz: a 140 Hz pulse train through two formants, with pauses.
V="if(lt(mod(t\,0.4)\,0.3)\,0.5*(0.6*sin(2*PI*700*t)+0.4*sin(2*PI*1200*t))*pow(abs(sin(PI*140*t))\,8)\,0.002*(random(0)-0.5))"
S="aevalsrc=exprs='$L|$R'"
M="aevalsrc=exprs='$L'"
C6="aevalsrc=exprs='$L|$R|0.3*sin(2*PI*330*t)|0.2*sin(2*PI*55*t)|0.2*sin(2*PI*880*t)|0.2*sin(2*PI*990*t)'"
$F -f lavfi -i "$S:s=48000:d=0.3" -c:a libopus -b:a 96k $P celt48s.opus
$F -f lavfi -i "$S:s=48000:d=0.2" -c:a libopus -b:a 64k -frame_duration 2.5 $P celt48s_2ms5.opus
$F -f lavfi -i "aevalsrc=exprs='$V':s=8000:d=0.5" -c:a libopus -b:a 8k -application voip $P silk8m.opus
$F -f lavfi -i "aevalsrc=exprs='$V':s=16000:d=0.5" -c:a libopus -b:a 16k -application voip -frame_duration 60 $P silk16m_60ms.opus
$F -f lavfi -i "aevalsrc=exprs='$V|$V':s=48000:d=0.4" -c:a libopus -b:a 32k -application voip $P hybrid48s.opus
$F -f lavfi -i "$C6:s=48000:d=0.2" -c:a libopus -b:a 160k $P surround51.opus
for f in celt48s celt48s_2ms5 silk8m silk16m_60ms hybrid48s surround51; do
  $F -c:a libopus -request_sample_fmt s16 -i $f.opus -c:a flac -sample_fmt s16 -compression_level 8 -metadata_header_padding 0 $f.ref.flac
done
$F -f lavfi -i "$M:s=24000:d=0.1" -c:a libopus -b:a 24k -metadata title="Тон 440" -metadata artist="MIND Core" \
   -metadata album="Album one" tagged.opus
# Constant bit rate, 10 ms frames: packets of one size, for packets of several frames made in tests/opus_host.rs.
$F -f lavfi -i "$S:s=48000:d=0.12" -c:a libopus -b:a 64k -vbr off -frame_duration 10 $P cbr48s.opus
# play's QEMU check (268-APP-0258): 1.5 s, 550 Hz on the left at half scale and 660 Hz on the right at a quarter (550, so
# that it is told from the 440 Hz of the MP3 played before it).
$F -f lavfi -i "aevalsrc=exprs='0.5*sin(2*PI*550*t)|0.25*sin(2*PI*660*t)':s=48000:d=1.5" -c:a libopus -b:a 96k \
   -metadata title="Тон 550" -metadata artist="MIND Core" play_tone.opus
