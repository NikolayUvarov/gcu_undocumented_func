#!/bin/sh
# The FLAC corpus of tests/flac_host.rs (268-APP-0253), made with FFmpeg's encoder: each file's STREAMINFO MD5 is the
# encoder's own hash of its input, which the decoder's output must match.
set -e
F="ffmpeg -hide_banner -loglevel error -y"
SIG1="aevalsrc=exprs='0.5*sin(2*PI*440*t)+0.1*sin(2*PI*3000*t)+0.004*(random(0)-0.5)'"
SIG2="aevalsrc=exprs='if(lt(t\,0.02)\,0\,0.4*sin(2*PI*440*t)+0.2*sin(2*PI*1234*t)+0.004*(random(0)-0.5))|0.3*sin(2*PI*660*t)+0.006*(random(1)-0.5)'"
SIX="aevalsrc=exprs='0.3*sin(2*PI*220*t)|0.3*sin(2*PI*330*t)|0.3*sin(2*PI*440*t)|0.01*(random(0)-0.5)|0.3*sin(2*PI*550*t)|0.3*sin(2*PI*660*t)'"
$F -f lavfi -i "$SIG1:s=44100:d=0.1" -c:a flac -sample_fmt s16 -lpc_type fixed -frame_size 1152 mono16_fixed.flac
$F -f lavfi -i "$SIG2:s=48000:d=0.1" -c:a flac -sample_fmt s16 -ch_mode mid_side -compression_level 8 -frame_size 1152 stereo16_mid_side.flac
$F -f lavfi -i "$SIG2:s=48000:d=0.06" -c:a flac -sample_fmt s16 -ch_mode left_side -frame_size 1152 stereo16_left_side.flac
$F -f lavfi -i "$SIG2:s=48000:d=0.06" -c:a flac -sample_fmt s16 -ch_mode right_side -frame_size 1152 stereo16_right_side.flac
$F -f lavfi -i "$SIG2:s=44100:d=0.06" -c:a flac -sample_fmt s16 -ch_mode indep -lpc_type none -compression_level 0 -frame_size 1152 stereo16_indep_none.flac
$F -f lavfi -i "$SIG2:s=96000:d=0.05" -c:a flac -sample_fmt s32 -bits_per_raw_sample 24 -compression_level 12 -max_prediction_order 32 -exact_rice_parameters 1 -max_partition_order 8 -frame_size 2048 stereo24_96k_lpc32.flac
$F -f lavfi -i "$SIG2:s=44100:d=0.05" -c:a flac -sample_fmt s32 -strict experimental -bits_per_raw_sample 32 -frame_size 1152 stereo32.flac
$F -f lavfi -i "$SIX:s=48000:d=0.05" -c:a flac -sample_fmt s16 -frame_size 1152 six16.flac
$F -f lavfi -i "$SIG1:s=22050:d=0.1" -c:a pcm_u8 u8.wav
$F -i u8.wav -c:a flac -sample_fmt s16 -frame_size 1152 wasted16.flac
rm u8.wav
$F -f lavfi -i "$SIG1:s=11025:d=0.1" -c:a flac -sample_fmt s16 -frame_size 1000 rate11025_frame1000.flac
$F -f lavfi -i "$SIG1:s=12000:d=0.05" -c:a flac -sample_fmt s16 -frame_size 192 rate12000_frame192.flac
$F -f lavfi -i "$SIG1:s=8000:d=0.1" -c:a flac -sample_fmt s16 -frame_size 256 rate8000_frame256.flac
# Tags and a front cover (an 8x8 PNG) on a short mono file.
$F -f lavfi -i "color=c=red:s=8x8" -frames:v 1 cover.png
$F -f lavfi -i "$SIG1:s=16000:d=0.05" -i cover.png -map 0 -map 1 -c:a flac -sample_fmt s16 -c:v copy -disposition:v attached_pic \
   -metadata:s:v comment="Cover (front)" -metadata TITLE="Тон 440" -metadata ARTIST="MIND Core" -frame_size 576 tagged.flac
rm cover.png
# play's QEMU check (268-APP-0255): 1.5 s at 44.1 kHz, 440 Hz on the left at half scale and 660 Hz on the right at a quarter.
$F -f lavfi -i "aevalsrc=exprs='0.5*sin(2*PI*440*t)|0.25*sin(2*PI*660*t)':s=44100:d=1.5" -c:a flac -sample_fmt s16 \
   -metadata TITLE="Тон 440" -metadata ARTIST="MIND Core" play_tone.flac
