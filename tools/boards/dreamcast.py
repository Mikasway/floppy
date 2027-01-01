"""The Dreamcast as it opens: its base and its board on the left, its lid on the right.

    python tools/boards/dreamcast.py

Writes assets/dc_interior.png and assets/dc_board.png, from scratch, no logo: Pillow and numpy.
"""
import math

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

import make_boards as mb
from make_boards import Board

W,H,S=360,212,4
OFF=(232,230,222) # blanc cassé
def sc(b): return tuple(int(round(v*S)) for v in b)
def sh(c,b): return tuple(max(0,min(255,v+b)) for v in c)+(255,)
class D:
    def __init__(s): s.im=Image.new('RGBA',(W*S,H*S),(0,0,0,0));s.d=ImageDraw.Draw(s.im)
    def mask(s,f): m=Image.new('L',s.im.size,0);f(ImageDraw.Draw(m));return m
    def fill(s,m,c): s.im.paste(Image.new('RGBA',s.im.size,c if len(c)==4 else c+(255,)),(0,0),m)
    def grad(s,m,top,bot,y0,y1,x=0):
        Y,X=np.mgrid[0:H*S,0:W*S];t=np.clip((Y/S-y0+(X/S)*x)/(y1-y0),0,1)[...,None]
        a=np.array(top)*(1-t)+np.array(bot)*t;i=Image.fromarray(np.dstack([a,np.full(t.shape,255.)]).round().astype(np.uint8));s.im.paste(i,(0,0),m)
    def soft(s,m,dx,dy,r,a,inside=None,c=(0,0,0)):
        b=ImageChops.offset(m,int(dx*S),int(dy*S)).filter(ImageFilter.GaussianBlur(r*S)).point(lambda v:int(v*a))
        if inside: b=ImageChops.multiply(b,inside)
        l=Image.new('RGBA',s.im.size,c+(0,));l.putalpha(b);s.im.alpha_composite(l)
    def line(s,p,c,w): s.d.line([(x*S,y*S) for x,y in p],fill=c if len(c)==4 else c+(255,),width=max(1,int(w*S)),joint='curve')
    def ell(s,x,y,r,c,ry=None): ry=ry or r;s.d.ellipse(sc((x-r,y-ry,x+r,y+ry)),fill=c if len(c)==4 else c+(255,))
    def rr(s,b,r,c,o=None,w=1): s.d.rounded_rectangle(sc(b),r*S,fill=c if len(c)==4 else c+(255,),outline=o and o+(255,),width=int(w*S))
BW,BH=174,176
def bow(x): return 6*(1-((x-BW/2)/(BW/2))**2) # l'avant bombé
def body(x0,y0,inset=0,drop=0):
    """Contour vu de dessus : arrière droit, flancs qui s'ouvrent à peine, avant bombé."""
    i=inset;p=[]
    def arc(cx,cy,r,a0,a1): 
        for k in range(9):
            a=math.radians(a0+(a1-a0)*k/8);p.append((cx+r*math.cos(a),cy+r*math.sin(a)))
    r=max(2,6-i);l=1.6
    arc(l+i+r,i+r,r,180,270);arc(BW-l-i-r,i+r,r,270,360)
    q=max(2,7-i)
    arc(BW-i-q,BH-6-i-q+drop+1,q,0,70)
    for k in range(1,24):
        x=BW-i-q-(BW-2*i-2*q)*k/24;p.append((x,BH-6-i+bow(x)+drop))
    arc(i+q,BH-6-i-q+drop+1,q,110,180)
    return [((x0+x)*S,(y0+y)*S) for x,y in p]
ROM=(20,40,74,114);SOCK=(79,74)
def draw():
    g=D();d=g.d;x0,y0=3,3
    # ---- socle : façade avant, puis le dessus
    fr=g.mask(lambda m:m.polygon(body(x0,y0,0,26),fill=255));top=g.mask(lambda m:m.polygon(body(x0,y0),fill=255))
    g.grad(fr,sh(OFF,-22)[:3],sh(OFF,-58)[:3],y0+BH-6,y0+BH+26)
    g.fill(top,OFF)
    # les quatre ports, sur la façade, chacun avec son repère de points
    for k in range(4):
        cx=x0+BW/2+(k-1.5)*37;yb=y0+BH+bow(cx-x0)-1
        g.rr((cx-15,yb-.5,cx+15,yb+17),6,sh(OFF,-74));g.rr((cx-14.4,yb+.6,cx+14.4,yb+17.4),6,sh(OFF,4))
        g.rr((cx-13,yb+1.6,cx+13,yb+16),5.4,(118,118,120));g.rr((cx-11.6,yb+2.8,cx+11.6,yb+15),4.6,(30,30,34))
        g.rr((cx-8.6,yb+5.4,cx+8.6,yb+12.4),2.6,(62,62,68))
        for j in range(5): g.d.rectangle(sc((cx-6.9+j*3.1,yb+7.2,cx-5.5+j*3.1,yb+10.8)),fill=(222,186,92,255))
    lip=g.mask(lambda m:m.polygon(body(x0,y0,1.2),fill=255));g.fill(ImageChops.subtract(top,lip),sh(OFF,-40));
    g.fill(lip,sh(OFF,8))
    wall=g.mask(lambda m:m.polygon(body(x0,y0,6),fill=255));g.fill(wall,sh(OFF,-66))
    fl=g.mask(lambda m:m.polygon(body(x0,y0,7.2),fill=255));g.grad(fl,(168,170,170),(190,191,189),y0,y0+BH)
    inv=ImageChops.invert(fl);g.soft(inv,1.5,2.5,2.2,.55,fl)
    # tôle de blindage, ses trous
    for hx in range(16,146,9): g.d.rectangle(sc((x0+hx,y0+9,x0+hx+5,y0+11)),fill=(96,98,100,255))
    # à droite : la baie du modem, le ventilateur
    bx=x0+149
    g.rr((bx,y0+10,bx+17,y0+118),2,sh(OFF,-70));g.rr((bx+.8,y0+10.6,bx+16.2,y0+116.8),1.6,sh(OFF,6))
    g.line([(bx+3,y0+30),(bx+14,y0+30)],sh(OFF,-34),.8);g.line([(bx+3,y0+100),(bx+14,y0+100)],sh(OFF,-34),.8);g.line([(bx+3,y0+31),(bx+14,y0+31)],(250,249,245),.6)
    g.ell(bx+8.5,y0+19,2.6,sh(OFF,-44));g.ell(bx+8.5,y0+19,1.3,(70,70,72));g.ell(bx+8.5,y0+109,2.6,sh(OFF,-44));g.ell(bx+8.5,y0+109,1.3,(70,70,72))
    g.rr((bx-2,y0+122,bx+18,y0+146),1.5,(20,20,23));g.ell(bx+8,y0+134,9.6,(44,44,49));g.ell(bx+8,y0+134,8.4,(14,14,16))
    for a in range(0,360,51):
        t=math.radians(a);g.line([(bx+8+3*math.cos(t),y0+134+3*math.sin(t)),(bx+8+8*math.cos(t+.5),y0+134+8*math.sin(t+.5))],(62,62,70),1.9)
    g.ell(bx+8,y0+134,3.4,(52,52,58));g.ell(bx+7.4,y0+133.4,1.4,(92,92,100))
    # la carte des manettes : ambre, juste derrière les quatre ports
    cb=(x0+16,y0+149,x0+146,y0+165)
    g.soft(g.mask(lambda m:m.rectangle(sc(cb),fill=255)),1,2,1.6,.5,fl)
    g.rr(cb,1,(150,92,30));g.rr((cb[0]+.7,cb[1]+.7,cb[2]-.7,cb[3]-.7),.8,(206,138,54))
    for a,b in((x0+22,x0+76),(x0+86,x0+140)):
        g.rr((a,y0+156,b,y0+165.5),1,(18,18,20));g.d.rectangle(sc((a+1,y0+156.6,b-1,y0+157.8)),fill=(64,64,70,255))
    for a in(26,40,54,96,112,128): g.d.rectangle(sc((x0+a,y0+151.6,x0+a+4,y0+153.4)),fill=(232,214,176,255));g.d.rectangle(sc((x0+a+1.2,y0+151.6,x0+a+2.8,y0+153.4)),fill=(120,54,32,255))
    g.rr((x0+76,y0+151,x0+86,y0+155),.6,(238,236,228))
    # colonnes de vis, comme sur la vraie coque
    for sx,sy in((12,12),(12,158),(162,158)):
        X,Y=x0+sx,y0+sy;g.ell(X+.6,Y+1,5.4,(110,110,108));g.ell(X,Y,5.2,sh(OFF,10));g.ell(X,Y,4.2,sh(OFF,-16));g.ell(X,Y,2.2,(58,58,60));g.ell(X-.4,Y-.4,1.1,(112,112,114))
    # ombre de la carte mère (la carte est une image à part, comme aujourd'hui)
    g.soft(g.mask(lambda m:m.rounded_rectangle(sc((x0+13,y0+16,x0+145,y0+145)),3*S,fill=255)),1.2,2.4,2,.5,fl)
    # ---- couvercle, vu de dessus
    x1=W-3-BW;cx,cy,R=x1+87.4,y0+88.4,74.6
    fr=g.mask(lambda m:m.polygon(body(x1,y0,0,9),fill=255));top=g.mask(lambda m:m.polygon(body(x1,y0),fill=255))
    g.grad(fr,sh(OFF,-34)[:3],sh(OFF,-66)[:3],y0+BH-6,y0+BH+9)
    g.fill(top,sh(OFF,-40));t2=g.mask(lambda m:m.polygon(body(x1,y0,1),fill=255));g.grad(t2,(243,242,236),(222,220,212),y0,y0+BH,.12)
    t3=g.mask(lambda m:m.polygon(body(x1,y0,3),fill=255));g.grad(t3,(236,235,228),(226,224,216),y0,y0+BH,.1)
    lid=g.mask(lambda m:m.ellipse(sc((cx-R,cy-R,cx+R,cy+R)),fill=255))
    g.soft(lid,0,2.4,3,.28,top)
    # joints en biais, des coins arrière au couvercle
    for q in(-1,1):
        a=(cx+q*81,y0+1.2);b=(cx+q*61,y0+44.8)
        g.line([a,b],(104,104,102),1.5);g.line([(a[0]+.9,a[1]),(b[0]+.9,b[1])],(252,252,248),.7)
    g.ell(cx,cy,R+.2,(74,78,84));g.ell(cx,cy+.5,R-1.1,(252,251,247));
    l2=g.mask(lambda m:m.ellipse(sc((cx-R+1.7,cy-R+1.7,cx+R-1.7,cy+R-1.7)),fill=255));g.grad(l2,(244,243,238),(220,218,210),cy-R,cy+R,.25)
    # le plateau central légèrement bombé
    c=g.mask(lambda m:m.ellipse(sc((cx-R*.77,cy-R*.86,cx+R*.77,cy+R*.80)),fill=255))
    g.soft(c,0,1.2,2.4,.16,l2);g.grad(c,(248,247,243),(229,227,220),cy-R,cy+R,.2)
    hi=ImageChops.subtract(c,ImageChops.offset(c,int(1.2*S),int(1.8*S)));g.soft(hi,0,0,.5,.8,c,(255,255,255))
    # le petit triangle de l'avant : translucide gris, pointe sombre
    ty=cy+R*.745;tip=(cx,y0+BH-1.8);hw=15.4
    tri=lambda m:m.polygon([(int(px*S),int(py*S)) for px,py in [(cx-hw,ty)]+[(cx+hw*k/8,ty-1.8*(1-(k/8)**2)*-1) for k in range(-7,8)]+[(cx+hw,ty),tip]],fill=255)
    T=g.mask(tri);o=T.filter(ImageFilter.MaxFilter(5));g.fill(o,(122,126,130));g.grad(T,(196,201,203),(150,157,162),ty,cy+R)
    low=ImageChops.subtract(T,g.mask(lambda m:m.ellipse(sc((cx-R,cy-R,cx+R,cy+R)),fill=255)));g.fill(low,(44,48,58))
    g.line([(cx-hw+2,ty+1),(cx-1.4,tip[1]-14)],(226,230,231),.8)
    # marche et ouverture : deux boutons ronds
    for q in(-1,1):
        X,Y=cx+q*65.6,y0+156.4
        g.ell(X,Y+.6,11,(250,249,245));g.ell(X,Y,10.6,(196,195,188));g.ell(X,Y,9.2,(112,114,116));b=g.mask(lambda m:m.ellipse(sc((X-8.4,Y-8.4,X+8.4,Y+8.4)),fill=255));g.grad(b,(224,227,226),(178,183,184),Y-8,Y+8)
        g.d.arc(sc((X-7,Y-7,X+7,Y+7)),190,300,fill=(250,251,250,255),width=int(.9*S))
    # les picots des flancs
    for q in(-1,1):
        for k in range(5):
            X=cx+q*(80.2-[0,1.0,1.4,1.0,0][k]*-.9);Y=cy-32+k*16;g.ell(X+.3,Y+.6,1.9,(150,150,146));g.ell(X,Y,1.7,(250,250,246))
    return g.im.resize((W,H),Image.LANCZOS)
def board():
    mb.ROM=ROM;b=Board(1998,(36,112,84),(24,88,66),(60,140,108),(236,240,236));b.keep=[ROM,(79,74,143,120)]
    s2=mb.sc
    b.outline(lambda m:m.rounded_rectangle(s2((16,19,146,146)),radius=3*mb.S,fill=255))
    hs=((23,26),(139,26),(139,139),(23,139))
    for x,y in hs: b.hole(x,y,2.6)
    b.bus(77,46,86,42,5,2.6);b.bus(77,62,86,66,3,2.6)
    for x in range(84,142,7): b.run([(x,71),(x,119),(x+3,123)],.9)
    b.qfp(ROM,(22,24,28));b.bga((88,30,118,60),(34,36,40),die=(150,154,160))
    b.tsop((124,34,142,46),(26,26,30));b.tsop((124,54,142,66))
    b.crystal(33,25,11,4.4);b.can(56,27,3.4,(40,40,46));b.can(66,27,3.4,(40,40,46));b.can(78,30,2.6,(40,40,46))
    b.sprinkle((30,117,74,121),4)
    b.text(31,138,'2026',9,anchor='ls');mb.mark(b.d,57,138,1.5,b.silk+(255,))
    b.im.putalpha(Image.composite(b.im.getchannel('A'),Image.new('L',b.im.size,0),b.mask));return b.im.resize((360,212),Image.LANCZOS)
if __name__ == '__main__':
    draw().save(mb.ROOT / 'assets/dc_interior.png')
    board().save(mb.ROOT / 'assets/dc_board.png')
