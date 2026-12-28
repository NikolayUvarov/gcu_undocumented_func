#!/usr/bin/env python3
"""Makes tests/data/read/pdf/pictures.pdf (266-APP-0330, 0333): a picture on each page, packed in one of the ways a PDF file
has. Each page says what it is of and how near it must be; tests/pdf_page_host.rs counts the pictures again and compares.

Run: python3 -I scripts/pdf_pictures.py OUT.pdf
Needs: numpy, Pillow with libtiff (faxes, JPEG) and the library OpenJPEG 2.5 (libopenjp2.so.7), called by ctypes. JBIG2 is
packed here, by T.88: no library at hand packs all of it. Made with Pillow 13.0.0 and OpenJPEG 2.5.0; others may give other bytes."""
import ctypes as C, io, random, struct, sys, tempfile, zlib
import numpy as np
from PIL import Image

# ---- A packer of JBIG2 ----
QE=[(0x5601,1,1,1),(0x3401,2,6,0),(0x1801,3,9,0),(0x0AC1,4,12,0),(0x0521,5,29,0),(0x0221,38,33,0),(0x5601,7,6,1),(0x5401,8,14,0),(0x4801,9,14,0),(0x3801,10,14,0),(0x3001,11,17,0),(0x2401,12,18,0),(0x1C01,13,20,0),(0x1601,29,21,0),(0x5601,15,14,1),(0x5401,16,14,0),(0x5101,17,15,0),(0x4801,18,16,0),(0x3801,19,17,0),(0x3401,20,18,0),(0x3001,21,19,0),(0x2801,22,19,0),(0x2401,23,20,0),(0x2201,24,21,0),(0x1C01,25,22,0),(0x1801,26,23,0),(0x1601,27,24,0),(0x1401,28,25,0),(0x1201,29,26,0),(0x1101,30,27,0),(0x0AC1,31,28,0),(0x09C1,32,29,0),(0x08A1,33,30,0),(0x0521,34,31,0),(0x0441,35,32,0),(0x02A1,36,33,0),(0x0221,37,34,0),(0x0141,38,35,0),(0x0111,39,36,0),(0x0085,40,37,0),(0x0049,41,38,0),(0x0025,42,39,0),(0x0015,43,40,0),(0x0009,44,41,0),(0x0005,45,42,0),(0x0001,45,43,0),(0x5601,46,46,0)]
class Enc:
    def __init__(s): s.a=0x8000; s.c=0; s.ct=12; s.b=None; s.out=bytearray()
    def put(s):
        if s.b is not None: s.out.append(s.b)
    def byteout(s):
        if s.b==0xFF: s.put(); s.b=s.c>>20; s.c&=0xFFFFF; s.ct=7; return
        if s.c>=0x8000000:
            if s.b is None: raise ValueError
            s.b+=1
            if s.b==0xFF: s.c&=0x7FFFFFF; s.put(); s.b=s.c>>20; s.c&=0xFFFFF; s.ct=7; return
        s.put(); s.b=(s.c>>19)&0xFF; s.c&=0x7FFFF; s.ct=8
    def renorm(s):
        while 1:
            s.a=(s.a<<1)&0xFFFF; s.c<<=1; s.ct-=1
            if s.ct==0: s.byteout()
            if s.a&0x8000: break
    def bit(s,cx,i,d):
        idx,mps=cx.get(i,(0,0)); q,nm,nl,sw=QE[idx]
        s.a-=q
        if d==mps:
            if s.a&0x8000==0:
                if s.a<q: s.a=q
                else: s.c+=q
                cx[i]=(nm,mps); s.renorm()
            else: s.c+=q
        else:
            if s.a<q: s.c+=q
            else: s.a=q
            cx[i]=(nl,1-mps if sw else mps); s.renorm()
    def flush(s):
        t=s.c+s.a; s.c|=0xFFFF
        if s.c>=t: s.c-=0x8000
        s.c<<=s.ct; s.byteout(); s.c<<=s.ct; s.byteout()
        if s.b!=0xFF: s.put()
        else: pass
        return bytes(s.out)+b"\xFF\xAC"
class Map:
    def __init__(s,w,h,v=0): s.w=w; s.h=h; s.d=[[v]*w for _ in range(h)]
    def get(s,x,y): return s.d[y][x] if 0<=x<s.w and 0<=y<s.h else 0
def generic(e,cx,m,t,at,tpgd):
    B={0:[(-1,0),(-2,0),(-3,0),(-4,0),0,(2,-1),(1,-1),(0,-1),(-1,-1),(-2,-1),1,2,(1,-2),(0,-2),(-1,-2),3],
       1:[(-1,0),(-2,0),(-3,0),0,(2,-1),(1,-1),(0,-1),(-1,-1),(-2,-1),(2,-2),(1,-2),(0,-2),(-1,-2)],
       2:[(-1,0),(-2,0),0,(1,-1),(0,-1),(-1,-1),(-2,-1),(1,-2),(0,-2),(-1,-2)],
       3:[(-1,0),(-2,0),(-3,0),(-4,0),0,(1,-1),(0,-1),(-1,-1),(-2,-1),(-3,-1)]}[t]
    B=[at[b] if isinstance(b,int) else b for b in B]
    last=0
    for y in range(m.h):
        if tpgd:
            same=int(y>0 and m.d[y]==m.d[y-1] or y==0 and not any(m.d[0]))
            e.bit(cx,[0x9B25,0x0795,0x00E5,0x0195][t],same^last); last=same
            if same: continue
        for x in range(m.w):
            c=0
            for i,(dx,dy) in enumerate(B): c|=m.get(x+dx,y+dy)<<i
            e.bit(cx,c,m.d[y][x])
def refine(e,cx,m,ref,dx,dy,t,at,tpgr):
    last=0
    for y in range(m.h):
        def flat(x): v={ref.get(x-dx+i,y-dy+j) for i in(-1,0,1) for j in(-1,0,1)}; return len(v)==1 and v.pop()
        if tpgr:
            same=int(all((lambda f: f is False or f==m.d[y][x])(flat(x)) for x in range(m.w)))
            e.bit(cx,0x100 if t==0 else 0x80,same^last); last=same
        for x in range(m.w):
            if tpgr and last and flat(x) is not False: continue
            R=lambda i,j: ref.get(x-dx+i,y-dy+j)
            M=lambda i,j: m.get(x+i,y+j)
            if t==0: L=[M(-1,0),M(1,-1),M(0,-1),M(*at[0]),R(1,1),R(0,1),R(-1,1),R(1,0),R(0,0),R(-1,0),R(1,-1),R(0,-1),R(*at[1])]
            else: L=[M(-1,0),M(1,-1),M(0,-1),M(-1,-1),R(1,1),R(0,1),R(1,0),R(0,0),R(-1,0),R(0,-1)]
            c=sum(b<<i for i,b in enumerate(L)); e.bit(cx,c,m.d[y][x])
def number(e,cx,v):
    p=1
    def b(d):
        nonlocal p
        e.bit(cx,p,d); p=(p<<1|d) if p<256 else ((p<<1|d)&511)|256
    if v is None: b(1); b(0); b(0); b(0); return   # S=1, V=0
    b(int(v<0)); n=abs(v)
    for i,(l,f) in enumerate([(2,0),(4,4),(6,20),(8,84),(12,340),(32,4436)]):
        if n<f+(1<<l):
            for _ in range(i): b(1)
            if i<5: b(0)
            for k in range(l-1,-1,-1): b((n-f)>>k&1)
            return
def iaid(e,cx,v,l):
    p=1
    for k in range(l-1,-1,-1): d=v>>k&1; e.bit(cx,p,d); p=p<<1|d
def seg(n,k,data,refs=(),page=1): return struct.pack(">IBB",n,k,len(refs)<<5)+bytes(refs)+bytes([page])+struct.pack(">I",len(data))+data
def page(w,h,flags=0): return seg(0,48,struct.pack(">IIIIBH",w,h,0,0,flags,0))
def region(w,h,x,y,op=0): return struct.pack(">IIIIB",w,h,x,y,op)
def at(l): return b"".join(struct.pack("bb",*a) for a in l)
NOM={0:[(3,-1),(-3,-1),(2,-2),(-2,-2)],1:[(3,-1)],2:[(2,-1)],3:[(2,-1)]}

# ---- OpenJPEG ----
L=C.CDLL("libopenjp2.so.7"); I,U,P,F=C.c_int,C.c_uint32,C.c_void_p,C.c_float
class Poc(C.Structure): _fields_=[(n,U) for n in "resno0 compno0 layno1 resno1 compno1 layno0 precno0 precno1".split()]+[("prg1",I),("prg",I),("order",C.c_char*5),("tile",U)]+[(f"x{i}",U) for i in range(24)]
N=C.c_char*4096
class Pack(C.Structure): _fields_=[(n,I) for n in "tile_size_on cp_tx0 cp_ty0 cp_tdx cp_tdy disto fixed quality".split()]+[("matrice",P),("comment",C.c_char_p),("csty",I),("prog_order",I),("poc",Poc*32),("numpocs",U),("layers",I),("rates",F*100),("dist",F*100),("res",I),("cbw",I),("cbh",I),("mode",I),("irreversible",I),("roi_comp",I),("roi_shift",I),("res_spec",I),("prcw",I*33),("prch",I*33),("infile",N),("outfile",N),("index_on",I),("index",N),("ox",I),("oy",I),("sx",I),("sy",I),("decod",I),("cod",I),("epc",I),("w1",I),("w2",I*16),("w3",I*16),("w4",I*16),("w5",I*16),("w6",I*16),("w7",I),("w8",I),("w9",I),("w10",I),("w11",I*16),("w12",I*16),("cinema",I),("maxcomp",I),("cprsiz",I),("tp_on",C.c_char),("tp_flag",C.c_char),("mct",C.c_char),("jpip",I),("mct_data",P),("maxcs",I),("rsiz",C.c_uint16)]
class CmpParm(C.Structure): _fields_=[(n,U) for n in "dx dy w h x0 y0 prec bpp sgnd".split()]
class Comp(C.Structure): _fields_=[(n,U) for n in "dx dy w h x0 y0 prec bpp sgnd resno_decoded factor".split()]+[("data",C.POINTER(C.c_int32)),("alpha",C.c_uint16)]
class Whole(C.Structure): _fields_=[(n,U) for n in "x0 y0 x1 y1 numcomps".split()]+[("space",I),("comps",C.POINTER(Comp)),("icc",P),("icclen",U)]
MSG=C.CFUNCTYPE(None,C.c_char_p,P)
errors=[]
note=MSG(lambda m,_: errors.append(m.decode(errors="replace").strip()))
for n,res,args in (("opj_create_compress",P,[I]),("opj_image_create",C.POINTER(Whole),[U,P,I]),("opj_stream_create_default_file_stream",P,[C.c_char_p,I]),("opj_setup_encoder",I,[P,P,P]),("opj_start_compress",I,[P,P,P]),("opj_encode",I,[P,P]),("opj_end_compress",I,[P,P]),("opj_stream_destroy",None,[P]),("opj_destroy_codec",None,[P]),("opj_image_destroy",None,[P]),("opj_create_decompress",P,[I]),("opj_setup_decoder",I,[P,P]),("opj_read_header",I,[P,P,P]),("opj_decode",I,[P,P,P]),("opj_set_error_handler",I,[P,MSG,P]),("opj_set_decoded_resolution_factor",I,[P,U]),("opj_encoder_set_extra_options",I,[P,P]),("opj_decoder_set_strict_mode",I,[P,I])):
    f=getattr(L,n); f.restype=res; f.argtypes=args
def pack(path,planes,prec=8,sgnd=0,steps=None,size=None,space=1,**k):
    """planes: arrays; steps: (dx,dy) of each; size: of the reference grid."""
    p=Pack(); L.opj_set_default_encoder_parameters(C.byref(p)); p.rsiz=0
    p.layers=1; p.rates[0]=0; p.disto=1
    for a,b in k.items():
        if a=="rates":
            p.layers=len(b)
            for i,v in enumerate(b): p.rates[i]=v
        elif a=="precincts":
            p.csty|=1; p.res_spec=len(b)
            for i,(w,h) in enumerate(b): p.prcw[i],p.prch[i]=w,h
        elif a=="tile": p.tile_size_on=1; p.cp_tdx,p.cp_tdy=b
        elif a=="pocs":
            p.numpocs=len(b)-1
            for i,(r0,c0,l1,r1,c1,o) in enumerate(b): q=p.poc[i]; q.resno0,q.compno0,q.layno1,q.resno1,q.compno1,q.prg1,q.tile=r0,c0,l1,r1,c1,o,1; q.order=[b"LRCP",b"RLCP",b"RPCL",b"PCRL",b"CPRL"][o]
        elif a=="csty": p.csty|=b
        elif a in("mct","tp_on","tp_flag"): setattr(p,a,bytes([b]))
        else: setattr(p,a,b)
    steps=steps or [(1,1)]*len(planes); ox,oy=k.get("ox",0),k.get("oy",0)
    H,W=size or planes[0].shape
    parms=(CmpParm*len(planes))()
    for c,(q,(dx,dy)) in enumerate(zip(planes,steps)): h,w=q.shape; parms[c]=CmpParm(dx,dy,w,h,ox,oy,prec,prec,sgnd)
    im=L.opj_image_create(len(planes),parms,space); im[0].x0,im[0].y0,im[0].x1,im[0].y1=ox,oy,ox+W,oy+H
    for c,q in enumerate(planes): a=np.ascontiguousarray(q,np.int32); C.memmove(im[0].comps[c].data,a.ctypes.data,a.nbytes)
    errors.clear(); codec=L.opj_create_compress(2 if str(path).endswith("jp2") else 0); L.opj_set_error_handler(codec,note,None)
    ok=L.opj_setup_encoder(codec,C.byref(p),im); st=L.opj_stream_create_default_file_stream(str(path).encode(),0)
    ok=ok and L.opj_start_compress(codec,im,st) and L.opj_encode(codec,st) and L.opj_end_compress(codec,st)
    L.opj_stream_destroy(st); L.opj_destroy_codec(codec); L.opj_image_destroy(im)
    if not ok: raise RuntimeError("; ".join(errors))

# ---- The pictures ----
W,H=96,64
y,x=np.mgrid[0:H,0:W]
DOTS=((x*x+3*y*y)//97+x//8)%3==0
COLOUR=np.stack([x*255//95,y*255//63,255-(x+y)*255//158],2).astype(np.uint8)
GRAY=((x*2+y)%256).astype(np.uint8)
def one(n,c): r=np.zeros(2623,bool); r[:n]=1; return r if c else ~r
RUNS=np.stack([one(n,c) for n in list(range(65))+list(range(128,2624,64))+[2560+63] for c in (0,1)])
objs=[b"<</Type/Catalog/Pages 2 0 R>>",b""]; kids=[]
def add(o): objs.append(o); return len(objs)
def stream(d,data): return add(b"<<%s/Length %d>>stream\n%s\nendstream"%(d,len(data),data))
def put(what,source,near,d,data,size=None,shown=None):
    w,h=size or (W,H); W2,H2=shown or (w,h)
    print(len(data),what,source)
    i=stream(b"/Type/XObject/Subtype/Image/Width %d/Height %d"%(w,h)+d,data)
    c=stream(b"",b"%d 0 0 %d 0 0 cm /I Do"%(W2,H2))
    kids.append(add(b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 %d %d]/Resources<</XObject<</I %d 0 R>>>>/Contents %d 0 R/What(%s)/Of/%s/Near %d>>"%(W2,H2,i,c,what.encode(),source.encode(),near)))
# ---- Fax ----
def tiff(a,comp,opts):
    f=io.BytesIO(); info={278:a.shape[0]}
    if opts is not None: info[292]=opts
    Image.fromarray(~a).save(f,"TIFF",compression=comp,tiffinfo=info); d=f.getvalue(); t=Image.open(f).tag_v2
    assert len(t[273])==1 and t.get(266,1)==1; return d[t[273][0]:t[273][0]+t[279][0]], t[262]
for a,of in ((DOTS,"Dots"),(RUNS,"Runs")):
    for what,comp,opts,own in (("by the row above","group4",None,b"/K -1"),("each row by itself","group3",0,b""),("either way","group3",5,b"/K 4/EndOfLine true"),("on whole bytes","tiff_ccitt",None,b"/EncodedByteAlign true/EndOfBlock false")):
        d,photo=tiff(a,comp,opts); h,w=a.shape
        put("fax, "+what,of,0,b"/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<<%s/Columns %d/Rows %d>>"%(own,w,h)+(b"/Decode[1 0]" if photo==1 else b""),d,(w,h))
# ---- JBIG2 ----
r=random.Random(3)
M=Map(W,H); M.d=[[int(v) for v in row] for row in DOTS]
def big(what,data,glob=None):
    p=b"/DecodeParms<</JBIG2Globals %d 0 R>>"%stream(b"",glob) if glob else b""
    put("JBIG2, "+what,"Dots",0,b"/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode"+p,data)
for t in range(4):
    a=[(-7,-3),(9,-2),(-12,0),(3,-6)][:len(NOM[t])] if t%2 else NOM[t]; e=Enc(); generic(e,{},M,t,a,1)
    big(f"generic {t}",page(W,H)+seg(1,38,region(W,H,0,0)+bytes([t<<1|8])+at(a)+e.flush()))
near=Map(W,H); near.d=[[v^int(r.random()<.03 and yy>20) for v in row] for yy,row in enumerate(M.d)]
for t in range(2):
    e=Enc(); generic(e,{},near,0,NOM[0],0); g=seg(1,36,region(W,H,0,0)+b"\0"+at(NOM[0])+e.flush()); a=[(-2,-3),(4,2)] if t==0 else []
    e=Enc(); refine(e,{},M,near,0,0,t,a,1-t)
    big(f"refined {t}",page(W,H)+g+seg(2,42,region(W,H,0,0)+bytes([t|(1-t)<<1])+at(a)+e.flush(),[1]))
# The picture cut into boxes of 8 by 8: shapes of a text, tiles of a halftone.
cells={}
def cell(m,cx,cy): return tuple(tuple(m.d[cy*8+j][cx*8+i] for i in range(8)) for j in range(8))
grid=[[cells.setdefault(cell(M,cx,cy),len(cells)) for cx in range(12)] for cy in range(8)]
shapes=[]
for c in cells: s=Map(8,8); s.d=[list(row) for row in c]; shapes.append(s)
n=len(shapes); long=(n-1).bit_length()
def shapes_of(t,all):
    e=Enc(); cx={}; dh,dw,ex={},{},{}; number(e,dh,8)
    for i,s in enumerate(all): number(e,dw,0 if i else 8); generic(e,cx,s,t,NOM[t],0)
    number(e,dw,None); number(e,ex,0); number(e,ex,len(all))
    return seg(1,0,struct.pack(">H",t<<10)+at(NOM[t])+struct.pack(">II",len(all),len(all))+e.flush(),page=0)
def text(corner,turned,logs,refined):
    all=shapes
    if refined: all=[Map(8,8) for _ in shapes]; [setattr(a,"d",[[v^int(r.random()<.06) for v in row] for row in s.d]) for a,s in zip(all,shapes)]
    e=Enc(); c=[{} for _ in range(9)]; names={}; rx={}; step=1<<logs; first=0; T0=-1; number(e,c[0],1)
    lines=range(12) if turned else range(8)
    for line in lines:
        # Where the corner of each lies across the lines.
        t0=line*8+(7 if (corner>1 if turned else corner in (0,2)) else 0); T=t0//step
        number(e,c[0],T-T0); T0=T; number(e,c[1],0-first); first=0
        for k in range(8 if turned else 12):
            if k: number(e,c[2],1)
            if logs: number(e,c[3],t0%step)
            sh=grid[k][line] if turned else grid[line][k]; iaid(e,names,sh,long)
            if refined:
                number(e,c[4],1); [number(e,c[i],0) for i in (5,6,7,8)]; refine(e,rx,shapes[sh],all[sh],0,0,refined-1,[(-1,-1),(-1,-1)],0)
        number(e,c[2],None)
    flags=(refined>0)<<1|logs<<2|corner<<4|turned<<6|(refined==2)<<15
    return all,seg(2,6,region(W,H,0,0)+struct.pack(">H",flags)+(at([(-1,-1),(-1,-1)]) if refined==1 else b"")+struct.pack(">I",96)+e.flush(),[1])
for corner,turned,logs,refined in ((1,0,0,0),(0,1,2,0),(2,0,3,1),(3,1,1,2)):
    all,t=text(corner,turned,logs,refined); big(f"text, corner {corner}, turned {turned}, strips of {1<<logs}, refined {refined}",page(W,H)+t,shapes_of(corner,all))
# Tiles by their numbers, planes of bits by one another.
e=Enc(); wide=Map(8*n,8); wide.d=[[v for s in shapes for v in s.d[j]] for j in range(8)]; generic(e,{},wide,0,[(-8,0),(-3,-1),(2,-2),(-2,-2)],0)
tiles=seg(1,16,bytes([0,8,8])+struct.pack(">I",n-1)+e.flush())
e=Enc(); cx={}; planes=[[[grid[j][i]>>b&1 for i in range(12)] for j in range(8)] for b in range(long)]; before=None
for b in range(long-1,-1,-1):
    m=Map(12,8); m.d=[[v^(before[j][i] if before else 0) for i,v in enumerate(row)] for j,row in enumerate(planes[b])]; generic(e,cx,m,0,NOM[0],0); before=planes[b]
big("a halftone",page(W,H)+tiles+seg(2,22,region(W,H,0,0)+b"\0"+struct.pack(">IIiiHH",12,8,0,0,8*256,0)+e.flush(),[1]))
# By codes of whole bits: the standard's tables, then the same ones brought along.
class Bits:
    def __init__(s): s.t=""
    def put(s,v,n): s.t+=format(v,"0%db"%n) if n else ""
    def code(s,c): s.t+=c
    def pad(s): s.t+="0"*(-len(s.t)%8)
    def bytes(s): s.pad(); return int("1"+s.t,2).to_bytes(len(s.t)//8+1,"big")[1:] if s.t else b""
def codes(lines):   # lines: (prefix length, …) → codes
    out=[None]*len(lines); c=0
    for l in range(1,33):
        for i,(p,*_) in enumerate(lines):
            if p==l: out[i]=format(c,"0%db"%l); c+=1
        c<<=1
    return out
T={1:[(1,4,0),(2,8,16),(3,16,272),(0,32,-1),(3,32,65808)],2:[(1,0,0),(2,0,1),(3,0,2),(4,3,3),(5,6,11),(0,32,-1),(6,32,75),(6,0,None)],4:[(1,0,1),(2,0,2),(3,0,3),(4,3,4),(5,6,12),(0,32,-1),(5,32,76)],
   6:[(5,10,-2048),(4,9,-1024),(4,8,-512),(4,7,-256),(5,6,-128),(5,5,-64),(4,5,-32),(2,7,0),(3,7,128),(3,8,256),(4,9,512),(4,10,1024),(6,32,-2049),(6,32,2048)],
   8:[(8,3,-15),(9,1,-7),(8,1,-5),(9,0,-3),(7,0,-2),(4,0,-1),(2,1,0),(5,0,2),(6,0,3),(3,4,4),(6,1,20),(4,4,22),(4,5,38),(5,6,70),(5,7,134),(6,7,262),(7,8,390),(6,10,646),(9,32,-16),(9,32,1670),(2,0,None)],
   11:[(1,0,1),(2,1,2),(4,0,4),(4,1,5),(5,1,7),(5,2,9),(6,2,13),(7,2,17),(7,3,21),(7,4,29),(7,5,45),(7,6,77),(0,32,-1),(7,32,141)]}
def say(b,t,v):
    lines=T[t]; cs=codes(lines)
    for (p,l,low),c in zip(lines,cs):
        if low is None:
            if v is None and p: b.code(c); return
        elif v is not None and p and l<32 and low<=v<low+(1<<l): b.code(c); b.put(v-low,l); return
    raise ValueError(v)
def table(t):   # Segment 53: ranges one after another, then below, above, and the mark.
    lines=T[t]; mark=any(low is None for *_,low in lines); own=[x for x in lines if x[2] is not None]; mid=own[:-2]; under,over=own[-2:]
    low=mid[0][2]; high=over[2]; b=Bits()
    for p,l,at_ in mid: b.put(p,4); b.put(l,5)
    b.put(under[0],4); b.put(over[0],4)
    if mark: b.put(lines[-1][0],4)
    return bytes([int(mark)|3<<1|4<<4])+struct.pack(">ii",low,high)+b.bytes()
for brought in (0,1):
    more=[]; tabs={}
    if brought:
        for k,t in enumerate((4,2,1,1,6,8,11)): more.append(seg(1+k,53,table(t),page=0))
    b=Bits(); say(b,4,8)
    for i in range(n): say(b,2,8 if i==0 else 0)
    say(b,2,None)
    if brought: g4,photo=tiff(np.array(wide.d,bool),"group4",None); g4=tiff(~np.array(wide.d,bool),"group4",None)[0] if photo==1 else g4; say(b,1,len(g4)); b.pad(); body=b.bytes()+g4
    else: say(b,1,0); b.pad(); body=b.bytes()+np.packbits(np.array(wide.d,bool),axis=1).tobytes()
    tail=Bits(); say(tail,1,0); say(tail,1,n)
    d=seg(8,0,struct.pack(">H",1|(3<<2|3<<4|1<<6|1<<7 if brought else 0))+struct.pack(">II",n,n)+body+tail.bytes(),refs=[1,2,3,4] if brought else [],page=0)
    # Names of the shapes: all of one length, said by a code for that length alone.
    b=Bits()
    for i in range(35): b.put(1 if i==long else 0,4)
    for _ in range(n): b.code("0")
    b.pad(); say(b,11,1); T0=-1
    for line in range(8):
        t0=line*8; say(b,11,t0-T0) ; T0=t0; say(b,6,0)
        for k in range(12):
            if k: say(b,8,1)
            b.put(grid[line][k],long)
        say(b,8,None)
    t=seg(9,6,region(W,H,0,0)+struct.pack(">H",1|1<<4)+struct.pack(">H",3|3<<2|3<<4 if brought else 0)+struct.pack(">I",96)+b.bytes(),refs=[8,5,6,7] if brought else [8])
    big("whole codes"+(", with tables of its own" if brought else ""),page(W,H)+t,b"".join(more)+d)
# ---- JPEG 2000 ----
planes=[COLOUR[:,:,c].astype(np.int32) for c in range(3)]
def two(what,of,near,ps,d=b"/ColorSpace/DeviceRGB",wrap=None,size=None,shown=None,**k):
    with tempfile.TemporaryDirectory() as own: f=own+"/x.j2k"; pack(f,ps,**k); data=open(f,"rb").read()
    if wrap: data=wrap(data)
    put("JPEG 2000, "+what,of,near,d+b"/Filter/JPXDecode",data,size,shown)
two("whole","Colour",0,planes,mct=1)
two("with a loss","Colour",3,planes,mct=1,irreversible=1,rates=[12,6])
two("styles all together","Colour",0,planes,mct=1,mode=63,cbw=16,cbh=8)
for o in range(5): two(f"order {o}, tiles, precincts, marks","Colour",0,planes,mct=0,prog_order=o,tile=(41,37),precincts=[(32,32),(16,16)],csty=6,res=4)
two("a region first","Colour",0,planes,mct=0,roi_comp=1,roi_shift=9)
two("orders that change","Colour",0,planes,mct=0,pocs=[(0,0,1,6,3,1),(0,0,2,3,3,4),(3,0,2,6,3,2)],rates=[4,0])
two("12 bits","Colour",0,[(p<<4)+7 for p in planes],prec=12,mct=1)
two("a step of two across","Colour",3,[planes[0],planes[1][:,::2],planes[2][:,::2]],steps=[(1,1),(2,1),(2,1)],mct=0)
def boxes(own,space=16):
    def box(t,d): return struct.pack(">I",8+len(d))+t+d
    def wrap(c):
        n=struct.unpack(">H",c[40:42])[0]
        return box(b"jP  ",b"\r\n\x87\n")+box(b"ftyp",b"jp2 \0\0\0\0jp2 ")+box(b"jp2h",box(b"ihdr",struct.pack(">IIHBBBB",H,W,n,7,7,0,0))+box(b"colr",b"\1\0\0"+struct.pack(">I",space))+b"".join(box(t,d) for t,d in own))+box(b"jp2c",c)
    return wrap
# Colours by a list; the list holds rows of colours, a dot says which.
keys={}; idx=np.array([[keys.setdefault((int(px)//16*17,int(px)//16*3,255-int(px)//16*17),len(keys)) for px in row] for row in GRAY],np.int32)
two("colours by a list","List",0,[idx],d=b"",wrap=boxes([(b"pclr",struct.pack(">HB",len(keys),3)+b"\7\7\7"+b"".join(bytes(k) for k in keys)),(b"cmap",b"".join(struct.pack(">HBB",0,1,c) for c in range(3)))]))
two("seen through","Through",1,planes+[GRAY.astype(np.int32)],d=b"/SMaskInData 1",wrap=boxes([(b"cdef",struct.pack(">H",4)+b"".join(struct.pack(">HHH",i,int(i==3),0 if i==3 else i+1) for i in range(4)))]),mct=0)
two("half of its size","Colour",4,[np.repeat(np.repeat(p,2,0),2,1) for p in planes],size=(W*2,H*2),shown=(W,H),mct=1)
# ---- JPEG ----
def jpeg(im,**k): f=io.BytesIO(); im.save(f,"JPEG",**k); return f.getvalue()
rgb=Image.fromarray(COLOUR)
put("JPEG","Colour",6,b"/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode",jpeg(rgb,quality=95,subsampling=0))
put("JPEG in passes","Colour",6,b"/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode",jpeg(rgb,quality=95,subsampling=0,progressive=True))
put("JPEG of four inks","Ink",4,b"/ColorSpace/DeviceCMYK/BitsPerComponent 8/Decode[1 0 1 0 1 0 1 0]/Filter/DCTDecode",jpeg(Image.merge("CMYK",[Image.new("L",(W,H),0) for c in range(3)]+[Image.fromarray(GRAY)]),quality=95,subsampling=0))
put("JPEG in gray","Gray",4,b"/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/DCTDecode",jpeg(Image.fromarray(GRAY),quality=97))
# ---- Plain and Flate ----
fl=b"/Filter/FlateDecode"; z=lambda a:zlib.compress(a if isinstance(a,bytes) else a.tobytes(),9)
def foretold(a,bpp,ways=5):
    out=b""; prev=np.zeros(a.shape[1],np.uint8)
    for i,row in enumerate(a):
        way=i%5 if ways==5 else 2 if i%5 else 4; left=np.concatenate([np.zeros(bpp,np.uint8),row[:-bpp]]).astype(int); up=prev.astype(int); ul=np.concatenate([np.zeros(bpp,np.uint8),prev[:-bpp]]).astype(int)
        p=left+up-ul; pa,pb,pc=abs(p-left),abs(p-up),abs(p-ul); pae=np.where((pa<=pb)&(pa<=pc),left,np.where(pb<=pc,up,ul))
        out+=bytes([way])+((row.astype(int)-[0,left,up,(left+up)//2,pae][way])&255).astype(np.uint8).tobytes(); prev=row
    return out
flat=COLOUR.reshape(H,-1); said=b"/DecodeParms<</Predictor 15/Colors 3/Columns 96>>"
put("Flate, rows foretold","Colour",0,b"/ColorSpace/DeviceRGB/BitsPerComponent 8"+said+fl,z(foretold(flat,3)))
put("16 bits","Colour",0,b"/ColorSpace/DeviceRGB/BitsPerComponent 16/DecodeParms<</Predictor 15/Colors 3/BitsPerComponent 16/Columns 96>>"+fl,z(foretold(np.repeat(flat.reshape(H,W,3,1),2,3).reshape(H,-1),6)))
put("1 bit, turned over","Dots",0,b"/ColorSpace/DeviceGray/BitsPerComponent 1/Decode[1 0]"+fl,z(np.packbits(DOTS,axis=1)))
put("4 bits by a list","List",0,b"/ColorSpace[/Indexed/DeviceRGB %d<%s>]/BitsPerComponent 4"%(len(keys)-1,b"".join(bytes(k) for k in keys).hex().encode())+fl,z((idx[:,::2]<<4|idx[:,1::2]).astype(np.uint8)))
soft=stream(b"/Type/XObject/Subtype/Image/Width 96/Height 64/ColorSpace/DeviceGray/BitsPerComponent 8"+fl,z(GRAY))
put("a soft mask","Through",1,b"/ColorSpace/DeviceRGB/BitsPerComponent 8/SMask %d 0 R"%soft+said+fl,z(foretold(flat,3)))
mask=stream(b"/Type/XObject/Subtype/Image/Width 96/Height 64/ImageMask true/BitsPerComponent 1"+fl,z(np.packbits(~DOTS,axis=1)))
put("a mask of dots","Masked",0,b"/ColorSpace/DeviceRGB/BitsPerComponent 8/Mask %d 0 R"%mask+said+fl,z(foretold(flat,3)))
put("a colour left out","Keyed",0,b"/ColorSpace/DeviceGray/BitsPerComponent 8/Mask[100 180]"+fl,z(GRAY))
put("a stencil","Dots",0,b"/ImageMask true/BitsPerComponent 1/Decode[1 0]"+fl,z(np.packbits(DOTS,axis=1)))
put("rows that are lacking","Half",0,b"/ColorSpace/DeviceRGB/BitsPerComponent 8"+said+fl,z(foretold(flat[:32],3)))
big_=np.repeat(np.repeat(COLOUR,5,0),3,1); put("made smaller","Colour",1,b"/ColorSpace/DeviceRGB/BitsPerComponent 8/DecodeParms<</Predictor 15/Colors 3/Columns 288>>"+fl,z(foretold(big_.reshape(H*5,-1),3,2)),(W*3,H*5),(W,H))
objs[1]=b"<</Type/Pages/Count %d/Kids[%s]>>"%(len(kids),b" ".join(b"%d 0 R"%k for k in kids))
out=b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n"; ats=[]
for i,o in enumerate(objs): ats.append(len(out)); out+=b"%d 0 obj\n%s\nendobj\n"%(i+1,o)
xr=len(out); out+=b"xref\n0 %d\n0000000000 65535 f \n"%(len(objs)+1)+b"".join(b"%010d 00000 n \n"%a for a in ats)+b"trailer\n<</Size %d/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n"%(len(objs)+1,xr)
open(sys.argv[1],"wb").write(out); print(len(out),"bytes",len(kids),"pages",n,"shapes")
