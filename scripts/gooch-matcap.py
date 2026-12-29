#!/usr/bin/env python3
# Usage: scripts/gooch-matcap.py 1F1F78 CCCC5C crates/operandi-app/assets/studiolights/gooch_tone.png
# Render the Gooch style as a 256x256 matcap: colour from |n.L|, L=(1,1,1)/sqrt3
# in view space, n=(x,y,sqrt(1-x^2-y^2)); lookup matches matcap.rs (uv=(px*.5+.5, .5-py*.5)).
import sys, math
from PIL import Image
cool=tuple(int(sys.argv[1][i:i+2],16) for i in (0,2,4)); warm=tuple(int(sys.argv[2][i:i+2],16) for i in (0,2,4))
N=256; img=Image.new('RGB',(N,N)); px=img.load(); k=1/math.sqrt(3)
for j in range(N):
  for i in range(N):
    x=(i+0.5)/N*2-1; y=1-(j+0.5)/N*2
    r=math.hypot(x,y)
    if r>1: x,y=x/r,y/r; r=1
    z=math.sqrt(max(0,1-r*r)); t=abs((x+y+z)*k)
    px[i,j]=tuple(round(c+(w-c)*t) for c,w in zip(cool,warm))
img.save(sys.argv[3])
