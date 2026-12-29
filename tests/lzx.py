"""Test vectors for the LZX reader: our own bytes, packed by Windows' makecab, reframed the way Forza's zips have it."""
import struct,subprocess,sys,random,os
def plain(kind,n):
    r=random.Random(7); o=bytearray()
    if kind=='text':
        w=['wheel','rim','glass','paint','door','light','hub','roof']
        while len(o)<n: o+=(r.choice(w)+' '+str(r.randrange(999))+'\n').encode()
    elif kind=='mixed':                       # long repeats, noise, E8 bytes
        while len(o)<n:
            k=r.randrange(4)
            if k==0: o+=bytes(r.randrange(256) for _ in range(r.randrange(400)))
            elif k==1: o+=bytes([r.randrange(256)])*r.randrange(700)
            elif k==2 and o: a=r.randrange(len(o)); o+=o[a:a+r.randrange(900)]
            else: o+=b'\xe8'+struct.pack('<i',r.randrange(-9000,9000))+b'abcd'
    else: o=bytearray(r.randrange(256) for _ in range(n))
    return bytes(o[:n])
def pack(d,name):
    open(name+'.raw','wb').write(d)
    subprocess.run(['makecab','/D','CompressionType=LZX','/D','CompressionMemory=17',name+'.raw',name+'.cab'],check=True,stdout=subprocess.DEVNULL)
    c=open(name+'.cab','rb').read(); at,=struct.unpack_from('<I',c,36); n,kind=struct.unpack_from('<HH',c,40); assert kind==0x1103,hex(kind)
    o=b''; left=len(d)
    for _ in range(n):
        _,p,u=struct.unpack_from('<IHH',c,at); x=c[at+8:at+8+p]; at+=8+p
        o+=(struct.pack('>H',p) if u==32768 else b'\xff'+struct.pack('>HH',u,p))+x; left-=u
    assert left==0
    open(name+'.lzx','wb').write(o); print(name,len(d),len(o),n)

import tempfile,zlib
here=os.path.dirname(os.path.abspath(__file__)); os.chdir(tempfile.mkdtemp()); t=''
for k,n in (('text',40001),('mixed',90003),('noise',33001)):
    d=plain(k,n); pack(d,k); open(os.path.join(here,k+'.lzx'),'wb').write(open(k+'.lzx','rb').read()); t+=f'const {k.upper()}: (usize, u32) = ({n}, {zlib.crc32(d)});\n'
open(os.path.join(here,'lzx.in'),'w',newline='\n').write(t)
