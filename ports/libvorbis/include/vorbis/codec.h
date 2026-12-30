#ifndef _vorbis_codec_h_
#define _vorbis_codec_h_

/* First-party Xiph libvorbis 1.3.7 `<vorbis/codec.h>` C ABI header (`ports/libvorbis/`, 650-DEV-0013). */

#include <ogg/ogg.h>

#ifdef __cplusplus
extern "C" {
#endif

#define OV_FALSE      (-1)
#define OV_EOF        (-2)
#define OV_HOLE       (-3)

#define OV_EREAD      (-128)
#define OV_EFAULT     (-129)
#define OV_EIMPL      (-130)
#define OV_EINVAL     (-131)
#define OV_ENOTVORBIS (-132)
#define OV_EBADHEADER (-133)
#define OV_EVERSION   (-134)
#define OV_ENOTAUDIO  (-135)
#define OV_EBADPACKET (-136)
#define OV_EBADLINK   (-137)
#define OV_ENOSEEK    (-138)

typedef struct vorbis_info {
    int  version;
    int  channels;
    long rate;
    long bitrate_upper;
    long bitrate_nominal;
    long bitrate_lower;
    long bitrate_window;
    void *codec_setup;
} vorbis_info;

typedef struct vorbis_comment {
    char **user_comments;
    int   *comment_lengths;
    int    comments;
    char  *vendor;
} vorbis_comment;

typedef struct vorbis_dsp_state {
    int          analysisp;
    vorbis_info *vi;
    float      **pcm;
    float      **pcmret;
    int          pcm_storage;
    int          pcm_current;
    int          pcm_returned;
    int          preextrapolate;
    int          eofflag;
    long         lW;
    long         W;
    long         nW;
    long         centerW;
    ogg_int64_t  granulepos;
    ogg_int64_t  sequence;
    void        *backend_state;
} vorbis_dsp_state;

typedef struct vorbis_block {
    float           **pcm;
    oggpack_buffer    opb;
    long              lW;
    long              W;
    long              nW;
    int               pcmend;
    int               mode;
    int               eofflag;
    ogg_int64_t       granulepos;
    ogg_int64_t       sequence;
    vorbis_dsp_state *vd;
    void             *localstore;
    long              localtop;
    long              localalloc;
    long              totaluse;
    void             *reap;
    void             *internal;
} vorbis_block;

void        vorbis_info_init(vorbis_info *vi);
void        vorbis_info_clear(vorbis_info *vi);
int         vorbis_info_blocksize(vorbis_info *vi, int zo);

void        vorbis_comment_init(vorbis_comment *vc);
void        vorbis_comment_add(vorbis_comment *vc, const char *comment);
void        vorbis_comment_add_tag(vorbis_comment *vc, const char *tag, const char *contents);
char       *vorbis_comment_query(vorbis_comment *vc, const char *tag, int count);
int         vorbis_comment_query_count(vorbis_comment *vc, const char *tag);
void        vorbis_comment_clear(vorbis_comment *vc);

int         vorbis_block_init(vorbis_dsp_state *v, vorbis_block *vb);
int         vorbis_block_clear(vorbis_block *vb);
void        vorbis_dsp_clear(vorbis_dsp_state *v);
const char *vorbis_version_string(void);

int         vorbis_synthesis_idheader(ogg_packet *op);
int         vorbis_synthesis_headerin(vorbis_info *vi, vorbis_comment *vc, ogg_packet *op);
int         vorbis_synthesis_init(vorbis_dsp_state *v, vorbis_info *vi);
int         vorbis_synthesis_restart(vorbis_dsp_state *v);
int         vorbis_synthesis(vorbis_block *vb, ogg_packet *op);
int         vorbis_synthesis_blockin(vorbis_dsp_state *v, vorbis_block *vb);
int         vorbis_synthesis_pcmout(vorbis_dsp_state *v, float ***pcm);
int         vorbis_synthesis_read(vorbis_dsp_state *v, int samples);

#ifdef __cplusplus
}
#endif

#endif /* _vorbis_codec_h_ */
