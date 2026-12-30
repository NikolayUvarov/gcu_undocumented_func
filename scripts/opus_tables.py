#!/usr/bin/env python3
"""Writes libmind/src/opus_tables.rs from the reference decoder extracted from RFC 6716 (268-APP-0258).

Usage: scripts/opus_tables.py SOURCE_DIR [--check]
SOURCE_DIR is the tree that RFC 6716's Appendix A extracts to (opus-rfc6716/, BSD-3-Clause, IETF Trust and others).
The tables are copied as they stand; --check compares the result with the committed file.
"""
import os
import re
import sys

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'libmind', 'src', 'opus_tables.rs')

# (file under SOURCE_DIR, C name, Rust name, Rust element type); a table is taken from its first definition.
TABLES = [
    ('celt/modes.c', 'eband5ms', 'EBANDS', 'i16'),
    ('celt/modes.c', 'band_allocation', 'BAND_ALLOCATION', 'u8'),
    ('celt/static_modes_fixed.h', 'window120', 'WINDOW', 'i16'),
    ('celt/static_modes_fixed.h', 'logN400', 'LOGN', 'i16'),
    ('celt/static_modes_fixed.h', 'cache_index50', 'CACHE_INDEX', 'i16'),
    ('celt/static_modes_fixed.h', 'cache_bits50', 'CACHE_BITS', 'u8'),
    ('celt/static_modes_fixed.h', 'cache_caps50', 'CACHE_CAPS', 'u8'),
    ('celt/static_modes_fixed.h', 'fft_twiddles48000_960', 'FFT_TWIDDLES', 'i16'),
    ('celt/static_modes_fixed.h', 'fft_bitrev480', 'FFT_BITREV480', 'i16'),
    ('celt/static_modes_fixed.h', 'fft_bitrev240', 'FFT_BITREV240', 'i16'),
    ('celt/static_modes_fixed.h', 'fft_bitrev120', 'FFT_BITREV120', 'i16'),
    ('celt/static_modes_fixed.h', 'fft_bitrev60', 'FFT_BITREV60', 'i16'),
    ('celt/static_modes_fixed.h', 'mdct_twiddles960', 'MDCT_TWIDDLES', 'i16'),
    ('celt/quant_bands.c', 'eMeans', 'E_MEANS', 'i8'),
    ('celt/quant_bands.c', 'e_prob_model', 'E_PROB_MODEL', 'u8'),
    ('celt/rate.c', 'LOG2_FRAC_TABLE', 'LOG2_FRAC_TABLE', 'u8'),
    ('silk/tables_other.c', 'silk_stereo_pred_quant_Q13', 'SILK_STEREO_PRED_QUANT_Q13', 'i16'),
    ('silk/tables_other.c', 'silk_stereo_pred_joint_iCDF', 'SILK_STEREO_PRED_JOINT_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_stereo_only_code_mid_iCDF', 'SILK_STEREO_ONLY_CODE_MID_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_LBRR_flags_2_iCDF', 'SILK_LBRR_FLAGS_2_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_LBRR_flags_3_iCDF', 'SILK_LBRR_FLAGS_3_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_lsb_iCDF', 'SILK_LSB_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_LTPscale_iCDF', 'SILK_LTPSCALE_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_type_offset_VAD_iCDF', 'SILK_TYPE_OFFSET_VAD_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_type_offset_no_VAD_iCDF', 'SILK_TYPE_OFFSET_NO_VAD_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_NLSF_interpolation_factor_iCDF', 'SILK_NLSF_INTERPOLATION_FACTOR_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_LTPScales_table_Q14', 'SILK_LTP_SCALES_TABLE_Q14', 'i16'),
    ('silk/tables_other.c', 'silk_uniform3_iCDF', 'SILK_UNIFORM3_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_uniform4_iCDF', 'SILK_UNIFORM4_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_uniform5_iCDF', 'SILK_UNIFORM5_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_uniform6_iCDF', 'SILK_UNIFORM6_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_uniform8_iCDF', 'SILK_UNIFORM8_ICDF', 'u8'),
    ('silk/tables_other.c', 'silk_NLSF_EXT_iCDF', 'SILK_NLSF_EXT_ICDF', 'u8'),
    ('silk/tables_gain.c', 'silk_gain_iCDF', 'SILK_GAIN_ICDF', 'u8'),
    ('silk/tables_gain.c', 'silk_delta_gain_iCDF', 'SILK_DELTA_GAIN_ICDF', 'u8'),
    ('silk/tables_LTP.c', 'silk_LTP_per_index_iCDF', 'SILK_LTP_PER_INDEX_ICDF', 'u8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_iCDF_0', 'SILK_LTP_GAIN_ICDF_0', 'u8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_iCDF_1', 'SILK_LTP_GAIN_ICDF_1', 'u8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_iCDF_2', 'SILK_LTP_GAIN_ICDF_2', 'u8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_vq_0', 'SILK_LTP_GAIN_VQ_0', 'i8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_vq_1', 'SILK_LTP_GAIN_VQ_1', 'i8'),
    ('silk/tables_LTP.c', 'silk_LTP_gain_vq_2', 'SILK_LTP_GAIN_VQ_2', 'i8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_CB1_NB_MB_Q8', 'SILK_NLSF_CB1_NB_MB_Q8', 'u8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_CB1_iCDF_NB_MB', 'SILK_NLSF_CB1_ICDF_NB_MB', 'u8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_CB2_SELECT_NB_MB', 'SILK_NLSF_CB2_SELECT_NB_MB', 'u8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_CB2_iCDF_NB_MB', 'SILK_NLSF_CB2_ICDF_NB_MB', 'u8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_PRED_NB_MB_Q8', 'SILK_NLSF_PRED_NB_MB_Q8', 'u8'),
    ('silk/tables_NLSF_CB_NB_MB.c', 'silk_NLSF_DELTA_MIN_NB_MB_Q15', 'SILK_NLSF_DELTA_MIN_NB_MB_Q15', 'i16'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_CB1_WB_Q8', 'SILK_NLSF_CB1_WB_Q8', 'u8'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_CB1_iCDF_WB', 'SILK_NLSF_CB1_ICDF_WB', 'u8'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_CB2_SELECT_WB', 'SILK_NLSF_CB2_SELECT_WB', 'u8'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_CB2_iCDF_WB', 'SILK_NLSF_CB2_ICDF_WB', 'u8'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_PRED_WB_Q8', 'SILK_NLSF_PRED_WB_Q8', 'u8'),
    ('silk/tables_NLSF_CB_WB.c', 'silk_NLSF_DELTA_MIN_WB_Q15', 'SILK_NLSF_DELTA_MIN_WB_Q15', 'i16'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_lag_iCDF', 'SILK_PITCH_LAG_ICDF', 'u8'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_delta_iCDF', 'SILK_PITCH_DELTA_ICDF', 'u8'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_contour_iCDF', 'SILK_PITCH_CONTOUR_ICDF', 'u8'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_contour_NB_iCDF', 'SILK_PITCH_CONTOUR_NB_ICDF', 'u8'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_contour_10_ms_iCDF', 'SILK_PITCH_CONTOUR_10_MS_ICDF', 'u8'),
    ('silk/tables_pitch_lag.c', 'silk_pitch_contour_10_ms_NB_iCDF', 'SILK_PITCH_CONTOUR_10_MS_NB_ICDF', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_pulses_per_block_iCDF', 'SILK_PULSES_PER_BLOCK_ICDF', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_rate_levels_iCDF', 'SILK_RATE_LEVELS_ICDF', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_shell_code_table0', 'SILK_SHELL_CODE_TABLE0', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_shell_code_table1', 'SILK_SHELL_CODE_TABLE1', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_shell_code_table2', 'SILK_SHELL_CODE_TABLE2', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_shell_code_table3', 'SILK_SHELL_CODE_TABLE3', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_shell_code_table_offsets', 'SILK_SHELL_CODE_TABLE_OFFSETS', 'u8'),
    ('silk/tables_pulses_per_block.c', 'silk_sign_iCDF', 'SILK_SIGN_ICDF', 'u8'),
    ('silk/pitch_est_tables.c', 'silk_CB_lags_stage2', 'SILK_CB_LAGS_STAGE2', 'i8'),
    ('silk/pitch_est_tables.c', 'silk_CB_lags_stage3', 'SILK_CB_LAGS_STAGE3', 'i8'),
    ('silk/pitch_est_tables.c', 'silk_CB_lags_stage2_10_ms', 'SILK_CB_LAGS_STAGE2_10_MS', 'i8'),
    ('silk/pitch_est_tables.c', 'silk_CB_lags_stage3_10_ms', 'SILK_CB_LAGS_STAGE3_10_MS', 'i8'),
    ('silk/table_LSF_cos.c', 'silk_LSFCosTab_FIX_Q12', 'SILK_LSF_COS_TAB_FIX_Q12', 'i16'),
    ('silk/resampler_rom.c', 'silk_resampler_up2_hq_0', 'SILK_RESAMPLER_UP2_HQ_0', 'i16'),
    ('silk/resampler_rom.c', 'silk_resampler_up2_hq_1', 'SILK_RESAMPLER_UP2_HQ_1', 'i16'),
    ('silk/resampler_rom.c', 'silk_resampler_frac_FIR_12', 'SILK_RESAMPLER_FRAC_FIR_12', 'i16'),
]


def strip_comments(text):
    text = re.sub(r'/\*.*?\*/', ' ', text, flags=re.S)
    return re.sub(r'//[^\n]*', ' ', text)


def table(source, path, name):
    with open(os.path.join(source, path), encoding='utf-8') as f:
        text = strip_comments(f.read())
    m = re.search(r'\b' + re.escape(name) + r'\s*(\[[^\]]*\]\s*)+=\s*\{', text)
    if not m:
        raise SystemExit(f'{path}: no table {name}')
    depth, i = 1, m.end()
    while depth:
        depth += {'{': 1, '}': -1}.get(text[i], 0)
        i += 1
    body = text[m.end():i - 1].replace('{', ',').replace('}', ',')
    return [value(e) for e in body.split(',') if e.strip()]

def value(expr):
    # An element is a number or a sum of numbers, as in `39083 - 65536`.
    if not re.fullmatch(r'\s*-?\s*(0x[0-9A-Fa-f]+|\d+)(\s*[-+]\s*(0x[0-9A-Fa-f]+|\d+))*\s*', expr):
        raise SystemExit(f'not a number: {expr.strip()}')
    total, sign = 0, 1
    for tok in re.findall(r'0x[0-9A-Fa-f]+|\d+|[-+]', expr):
        if tok in '+-':
            sign = -1 if tok == '-' else 1
        else:
            total += sign * int(tok, 0)
            sign = 1
    return total


def render(source):
    out = ['//! Opus\'s tables, copied from the reference decoder of RFC 6716 (Appendix A) by `scripts/opus_tables.py`; do not edit.',
           '//! Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO,',
           '//! Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause, LICENSES/BSD-3-Clause-opus.txt.',
           '#![allow(dead_code)]', '']
    for path, cname, rname, ty in TABLES:
        values = table(source, path, cname)
        out.append(f'/// `{cname}` of `{path}`.')
        out.append(f'pub static {rname}: [{ty}; {len(values)}] = [')
        for k in range(0, len(values), 16):
            out.append('    ' + ', '.join(str(v) for v in values[k:k + 16]) + ',')
        out.append('];')
        out.append('')
    return '\n'.join(out)


def main():
    args = [a for a in sys.argv[1:] if a != '--check']
    if len(args) != 1:
        raise SystemExit(__doc__)
    text = render(args[0])
    if '--check' in sys.argv:
        with open(OUT, encoding='utf-8') as f:
            if f.read() != text:
                raise SystemExit('opus_tables.rs differs from the reference tables')
        print('opus_tables.rs matches')
        return
    with open(OUT, 'w', encoding='utf-8') as f:
        f.write(text)
    print('wrote', OUT)


if __name__ == '__main__':
    main()
