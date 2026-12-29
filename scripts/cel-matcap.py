#!/usr/bin/env python3
# Usage: scripts/cel-matcap.py crates/operandi-app/assets/studiolights/cel_toon.png
# Render the Cel Shading style as a 256x256 matcap, as seen straight on
# (eye along +Z): the style's light, bands and outline from
# display_shading.rs (CEL_*). Lookup matches matcap.rs.
import sys, math
from PIL import Image
L=(0.,0.67,0.74); n=math.sqrt(sum(c*c for c in L)); L=tuple(c/n for c in L)
H=(L[0],L[1],L[2]+1.); n=math.sqrt(sum(c*c for c in H)); H=tuple(c/n for c in H)
N=256; img=Image.new('RGB',(N,N)); px=img.load()
for j in range(N):
  for i in range(N):
    x=(i+0.5)/N*2-1; y=1-(j+0.5)/N*2
    r=math.hypot(x,y)
    if r>1: x,y=x/r,y/r; r=1
    z=math.sqrt(max(0,1-r*r)); v=(x,y,z)
    dot=lambda a:sum(p*q for p,q in zip(v,a))
    if z<0.42: g=0x40
    elif dot(H)>0.94: g=0x0A
    elif dot(L)>0.59: g=0x7A
    else: g=0x62
    px[i,j]=(g,g,g)
img.save(sys.argv[1])
