// What things are made of. A colour can name its material after a bar: '#8d5630|wood'. Everything is worked out in the shader, so there are no picture files, and any venue can use any of it.
// Boxes also get softened edges here: the light rolls over each corner as it would on a real table, without any extra geometry.
import * as THREE from 'three'
import { microtexture } from './world/microtexture.js'

const NAMES = ['paint', 'wood', 'marble', 'cloth', 'leather', 'steel', 'brass', 'glaze', 'tile', 'brick', 'carpet', 'concrete', 'food', 'bottle', 'art', 'velvet', 'cane', 'slab', 'lattice', 'glow', 'chalk', 'paver', 'shingle', 'label', 'pastry', 'icing', 'turf', 'photovoltaic', 'sandstone', 'terrazzo', 'parquet', 'rooftile', 'encaustic', 'persian', 'chevron', 'oldbrick', 'lino', 'herring', 'bark', 'walltile']
export const MAT = Object.fromEntries(NAMES.map((n, i) => [n, i])), ART = 14
const seen = new Map()
// '#hex|material' -> colour and material number
export const read = (s) => { let o = seen.get(s); if (!o) { const [h, m] = String(s).split('|'); if (m && !(m in MAT)) throw new Error(`no such material: ${m}`); seen.set(s, (o = { c: new THREE.Color(h), m: MAT[m] || 0, hex: h })) } return o }
export const plain = (s) => read(s).hex
// gives a colour a material unless it already names one
export const of = (s, m) => (typeof s === 'string' && s[0] === '#' && !s.includes('|') ? `${s}|${m}` : s)

export const HEAD = 'varying vec4 vEdge; varying float vMat; varying vec3 vLo; uniform float lit, rainfall; uniform sampler2D pictures, fibreMap; float sRough, sMetal, sGlow, reliefMM;\n'
// st: stripes (see Bag). vEdge: metres across the face from its middle, first along the grain, and half its size (negative: no softened edge).
export const PATTERN = /* glsl */`
  sRough = -1.; sMetal = 0.; sGlow = 0.;
  { int id = int(floor(vMat + .001)); float sd = fract(vMat) * 91.7, px = length(fwidth(vWo)) + 1e-5; bool flat_ = abs(vEdge.z) > 0.; vec2 f = flat_ ? vEdge.xy : vec2(vLo.y, vLo.x + vLo.z); vec3 c = diffuseColor.rgb, q = vLo; float near = 1. - smoothstep(.004, .02, px), mid = 1. - smoothstep(.02, .1, px), seeing = saturate(dot(normalize(vNormal), normalize(vViewPosition))), rim = pow(1. - abs(seeing), 3.);
    // In metres, with the long axis along each board. The procedural
    // field supplies a filtered footprint as well as a colour variation.
    vec2 tex = f * (id == 3 || id == 15 ? 3.1 : 1.13) + fract(vec2(.17,.73)*sd);
    vec4 micro = texture2D(fibreMap,tex) - .5;
    reliefMM = 0.;
    if (id == 0) {
      c *= 1. + micro.r*.083 + micro.a*.092;
      sRough = .67 + .21*micro.a;
      reliefMM = .32*micro.r + .57*micro.a;
    } else if (id == 1) {
      float board = vSt.y > 0. ? floor(vSt.x) : 0.;
      float variation = hash31(vec3(board, floor(sd*13.),3.));
      vec2 g = f + vec2(variation*19., variation*7.);
      float flow = grain(vec3(g.x*.78, g.y*4.2, sd));
      float a = grain(vec3(g.x*1.4,g.y*24.,variation*9.));
      float ring = abs(sin(g.y*46. + flow*7.));
      float pores = micro.g*.58 + micro.r*.19 + .31*(ring-.62);
      float vein = mid*((a-.5)*.37 + (ring-.62)*.14) + .3*micro.g;
      float hue = variation-.5;
      c *= vec3(1.) + vec3(.84,1.,1.12)*vein + hue*(vSt.y > 0. ? .28 : .12);
      c *= 1.-.17*mid*smoothstep(.15,.38,pores);
      float seam=0.;
      if (vSt.y > 0. && vEdge.z < -1.) {
        float e = abs(fract(g.x/1.9)-.5);
        seam = mid*smoothstep(.5-.0016-px*.5,.5,e);
        c *= 1.-.47*seam;
      }
      reliefMM = .84*pores + .48*a - 1.7*seam;
      sRough = .405 + .113*a - .081*hue + .19*micro.g + .084*seam;
    }
    else if (id == 2 || id == 17) { vec3 p = vWo * 1.9; float s = 0.; if (id == 17) { vec2 t = f / .8, k = abs(fract(t) - .5); s = hash31(vec3(floor(t), 4.)); float e = max(k.x, k.y); p += s * 17.; c *= 1. + (s - .5) * .09; c *= 1. - .3 * (1. - smoothstep(.02, .12, px)) * smoothstep(.5 - .0035 - px, .5 - .001, e); }
      float n = grain(p * 1.7) + .5 * grain(p * 4.1), v = pow(1. - abs(sin((p.x + p.y * .8 - p.z * .6) * 2.1 + n * 5.)), 18.), u = pow(1. - abs(sin((p.x * .5 - p.y + p.z) * 3.3 + n * 7.)), 26.); float deep = id == 2 ? 1. : .35, dark = dot(c, vec3(.33)); vec3 vein = dark < .16 ? c * 1.7 + .025 : c * .62; c = mix(c * (1. + (n - .75) * .3 * deep), vein, saturate(v * .6 + u * .32) * deep * mid); c *= 1. + .138*micro.a;
      sRough = (id == 2 ? .195 : .34) + .127*micro.a + .046*mid*v;
      reliefMM = .3*micro.a - .036*mid*v;
    }
    else if (id == 3 || id == 10 || id == 15) {
      float drape = grain(q * 6.7)-.5;
      float pile = id == 10 ? micro.r : micro.b;
      c *= 1. + pile*.35 + micro.a*.23 + drape*(id == 15 ? .34 : .13);
      c += c*rim*(id == 15 ? 1.23 : .45);
      reliefMM = pile*(id == 10 ? 2.1 : .43) + micro.a*.61;
      sRough = .89 + .087*micro.a;
    }
    else if (id == 4) {
      float hide = grain(q*14.)-.5;
      float crease = .5-abs(micro.a+hide*.17);
      c *= 1. + hide*.21 + .19*micro.r + .26*(crease-.41);
      sRough = .46+.13*hide+.29*(crease-.41);
      reliefMM = micro.r*.31 + crease*1.06;
    }
    else if (id == 5 || id == 6) {
      float brush = .74*micro.g + .16*micro.r;
      float patina = grain(q*9.)-.5;
      c *= 1. + brush*.18 + patina*(id == 6 ? .22 : .072);
      sRough = (id == 5 ? .294 : .236) + .138*micro.a + .161*brush;
      sMetal = id == 5 ? .81 : .874;
      reliefMM = .216*brush + .115*micro.a;
    }
    else if (id == 7) { c += c * rim * .2; sRough = .1; }
    else if (id == 8) { vec2 t = f / vec2(.15, .075); t.x += .5 * mod(floor(t.y), 2.); vec2 k = abs(fract(t) - .5) * vec2(.15, .075), h = vec2(.075, .0375) - k; float s = hash31(vec3(floor(t), 2.)), e = min(h.x, h.y), g = 1. - smoothstep(.0012, .0022 + px, e), far = smoothstep(.012, .04, px); vec3 grout = dot(c, vec3(.33)) > .5 ? c * .5 : c * .55 + .06; c *= 1. + (s - .5) * .1 + (1.-smoothstep(.003, .007, e)) * .08; c = mix(c, grout, mix(g, .07, far)); sRough = mix(.17+.078*micro.a, .83, mix(g,.07,far)); reliefMM = .17*micro.a - 1.81*g*(1.-far); }
    else if (id == 9) { vec2 t = f / vec2(.24, .082); t.x += .5 * mod(floor(t.y), 2.); vec2 h = vec2(.12, .041) - abs(fract(t) - .5) * vec2(.24, .082); float s = hash31(vec3(floor(t), 5.)), e = min(h.x, h.y) + (grain(q * 60.) - .5) * .004, g = 1. - smoothstep(.004, .008 + px, e), far = smoothstep(.02, .06, px); c *= 1.02 + (s - .5)*.36*(1.-far) + (grain(q * 30.) - .5) * .2 * mid; c = mix(c, vec3(.62, .59, .54), mix(g, .16, far)); sRough = .91; reliefMM = micro.a*4.1 + micro.r*.94 - 4.4*g*(1.-far); }
    else if (id == 11) { float a = grain(vWo * .9), b = grain(vWo * 3.7), s = .5+micro.r; c *= 1. + (a - .5) * .26 + (b - .5) * .14 + (s - .5) * .14 * near; sRough = .51 + .19*b + .22*micro.a; reliefMM = .94*micro.r + 1.5*micro.a; }
    else if (id == 12) { float a = grain(q * 60.), b = grain(q * 170.); c *= .78 + a * .42 + (b - .5) * .3 * near; c += vec3(.05, .025, 0.) * a; sRough = .5; }
    else if (id == 13) { c = c * .7 + c * rim * 1.6; sRough = .05; }
    else if (id == 14) { vec2 uv = flat_ ? vEdge.xy / max(abs(vEdge.z), abs(vEdge.w)) * .5 + .5 : vec2(.5); float n = floor(vColor.r * 16.); vec2 cell = vec2(mod(n, 4.), 3. - floor(n / 4.)); c = texture2D(pictures, (cell + clamp(uv, .004, .996)) / 4.).rgb; sRough = .6; }
    else if (id == 16) { vec2 t = f / .014; float a = abs(sin(t.x * 3.1416)), b = abs(sin(t.y * 3.1416)), w = mod(floor(t.x) + floor(t.y), 2.) < 1. ? a : b; c *= mix(.8, .42 + .75 * w, 1. - smoothstep(.003, .009, px)); sRough = .7; }
    else if (id == 18) { vec2 t = f / .2, k = fract(t) - .5; float a = abs(k.x) + abs(k.y), m = mod(floor(t.x) + floor(t.y), 2.); float on = m < 1. ? step(.32, a) : step(a, .3) * step(.13, a); on = mix(on, .5, smoothstep(.03, .09, px)); c = mix(vec3(.86, .84, .78), vec3(.035), on); sRough = .22; }
    else if (id == 19) { sGlow = 1.; sRough = .6; }
    else if (id == 20) { c *= 1. + (grain(q * 4.) - .5) * .5; sRough = 1.; }
    else if (id == 28) {
      // Unequal ashlar blocks, iron-rich bedding planes and chisel marks.
      float row=floor(f.y/.31);
      float block=.52+.31*hash31(vec3(row,sd,13.));
      vec2 grid=vec2(f.x/block+.38*row,f.y/.31);
      float tint=hash31(vec3(floor(grid),sd))-.5;
      vec2 gap=(.5-abs(fract(grid)-.5))*vec2(block,.31);
      float d=min(gap.x,gap.y)+.0023*micro.a;
      float joint=1.-smoothstep(.001-px*.45,.007+px*.51,d);
      float bed=grain(vec3(f*vec2(1.3,28.),sd+tint*22.))-.5;
      float rock=grain(vec3(f*vec2(4.,11.),sd))-.5;
      c*=1.+.43*tint+.32*rock+.32*bed*mid+.26*micro.a+.26*micro.r;
      c*=vec3(1.,1.-tint*.1,1.-tint*.22);
      c=mix(c,c*.47+vec3(.039),joint*(1.-smoothstep(.028,.15,px)));
      reliefMM=2.5*micro.a+1.36*bed+1.4*micro.r-6.2*joint;
      sRough=.79+.13*bed+.1*micro.a;
    }
    else if (id == 29) {
      // Chips of marble and dark aggregate, ground flush with the cement.
      vec2 g=f*31.6, cell=floor(g);
      float r=hash31(vec3(cell,sd)), z=hash31(vec3(cell,sd+7.3));
      vec2 t=fract(g)-.5+(vec2(r,z)-.5)*.37;
      float chip=max(abs(t.x+.35*t.y)*1.18,abs(t.y-.25*t.x));
      float aa=clamp(px*18.,.015,.75);
      float weight=1.-smoothstep(.06+.17*z-aa,.13+.18*z+aa,chip+.08*micro.r);
      vec3 fleck=r<.27 ? c*.23 : r<.61 ? c*1.44 : c*vec3(.94,.64,.52);
      c=mix(c,fleck,weight*(1.-smoothstep(.009,.036,px)));
      c*=.992+micro.r*.14+micro.a*.113;
      sRough=.35+.083*micro.a+.08*micro.r-.068*weight;
      reliefMM=.31*micro.r-.17*weight;
    }
    else if (id == 30) {
      // Basket weave parquet. Each square holds five individually oiled
      // hardwood strips, rotated a quarter turn against its neighbours.
      vec2 sq=mat2(.7071,-.7071,.7071,.7071)*f/.52;
      vec2 cell=floor(sq), strip=fract(sq);
      if (mod(cell.x+cell.y,2.)>.5) strip=strip.yx;
      strip.y*=5.;
      float tint=hash31(vec3(cell,floor(strip.y)+sd))-.5;
      vec2 l=fract(strip);
      vec2 gap=(.5-abs(l-.5))*vec2(.52,.104);
      float seam=(1.-smoothstep(.0002-px*.41,.0016+px*.5,min(gap.x,gap.y)))*mid;
      float cut=grain(vec3(l*vec2(1.1,5.9),31.*tint))-.5;
      c*=1.+vec3(.40,.46,.51)*tint+.28*cut*mid+.21*micro.g;
      c*=1.-seam*.52;
      reliefMM=.51*cut+.64*micro.g-1.48*seam;
      sRough=.39+.094*tint+.044*cut+.082*micro.g;
    }
    else if (id == 26) {
      // Larger, cooler changes in sod, with individual tufts only where
      // their projected width is resolvable. Keep the grain in world space.
      vec2 field = vWo.xz;
      vec4 tufts = texture2D(fibreMap,field*.258)-.5;
      vec4 nap = texture2D(fibreMap,mat2(.79,-.61,.61,.79)*field*.57 + .085*tufts.aa)-.5;
      float growth = .58*(grain(vWo*.51)-.5) + .66*tufts.a + .35*nap.a;
      float straw = smoothstep(.085,.32,growth);
      float blade = .62*nap.g + .38*tufts.g;
      float rows = .057*sin(.67*field.y+field.x*3.84+growth);
      c *= mix(vec3(.608,.829,.812),vec3(.929,.94,.81),straw);
      c *= 1.+ .29*growth + rows + .57*blade + .38*tufts.r;
      c *= 1.-.243*rainfall;
      reliefMM = 8.4*blade + 9.7*tufts.r + 6.3*growth;
      sRough=.935-.218*rainfall;
    }
    else if (id == 27) {
      vec2 uv=q.xz*vec2(6.27,6.);
      vec2 d=.5-abs(fract(uv)-.5);
      float border=(1.-smoothstep(.0,.016+px*2.8,min(d.x,d.y)))*(1.-smoothstep(.016,.086,px));
      c*=.9+.11*hash31(vec3(floor(uv),5.));
      c+=vec3(.06,.075,.09)*border;
      sRough=.124; sMetal=.241;
    }
    else if (id == 22) {
      float row=vWo.y/.123, seam=fract(row);
      float az = (abs(normalize(vNormal*mat3(viewMatrix)).x)>.5 ? vWo.z : vWo.x)/.267;
      float edge=az+.5*mod(floor(row),2.);
      float shingle=hash31(vec3(floor(edge),floor(row),6.5));
      float rib=(.71+.19*seam+.27*shingle)*(.78+.22*smoothstep(.034,.196,seam));
      rib*=.91+.09*smoothstep(.006,.082,fract(edge));
      c*=mix(rib,.88,smoothstep(.29,.84,fwidth(row)));
      sRough=.73;
    }
    else if (id == 21) {
      vec2 tile = q.xz / vec2(1.04,.55);
      tile.x += .5*mod(floor(tile.y),2.);
      vec2 d = (.5-abs(fract(tile)-.5))*vec2(1.04,.55);
      float grout=(1.-smoothstep(.001,.005+px*.47,min(d.x,d.y)))*(1.-smoothstep(.02,.12,px));
      float n=grain(vWo*vec3(4.,4.,19.))*.44+grain(vWo*2.2)*.56;
      float t=hash31(vec3(floor(tile),91.));
      c*=.79+t*.19+n*.24+near*(grain(q*125.)-.5)*.29;
      c*=1.-grout*.47;
      sRough=.48+.24*n+.18*micro.a; reliefMM=1.23*micro.a+.68*micro.r-3.4*grout;
    }
    else if (id == 31) {
      // Marseilles roof tiles: f runs along the eave and up the slope. Each has two rolls and a pan, and its foot laps the course below.
      vec2 t = f/vec2(.208,.342), cell = floor(t), u = fract(t);
      float tone = hash31(vec3(cell,3.)), dirt = hash31(vec3(cell,11.));
      float soot = grain(vWo*.83)*.6+grain(vWo*3.1)*.4, moss = smoothstep(.55,.8,grain(vWo*vec3(1.7,1.7,1.7)+9.));
      float close = 1.-smoothstep(.03,.12,px), middle = 1.-smoothstep(.09,.34,px);
      float roll = .5+.5*cos(12.566*u.x), joint = 1.-smoothstep(.02,.05+px*2.,min(u.x,1.-u.x));
      float lap = 1.-smoothstep(.0,.13+px,u.y), foot = smoothstep(.86-px,.985,u.y);
      c *= mix(vec3(1.),vec3(.8,.72,.7)+vec3(.34,.42,.44)*tone,.85);
      c = mix(c,c*vec3(.62,.5,.47),step(.9,dirt)*.7);
      c *= mix(1.,.62+.62*soot,.8);
      c = mix(c,vec3(.17,.165,.13),moss*.34);
      c *= 1.-middle*(.46*foot+.1*lap)-close*(.17*(1.-roll)+.26*joint);
      reliefMM = close*(15.*roll-9.*joint)+12.*(1.-u.y);
      sRough = .84;
    }
    else if (id == 32) {
      // Encaustic floor tiles, 20 cm square: a green panel in a cream frame, turned a quarter turn from each tile to the next, ochre squares where the dark bands cross.
      vec2 t = q.xz/.2, cell = floor(t), k = abs(fract(t)-.5);
      if (mod(cell.x+cell.y,2.) > .5) k = k.yx;
      float aa = px*3.4, worn = hash31(vec3(cell,8.))-.5;
      vec2 frame = k-vec2(.452,.315), panel = k-vec2(.35,.195), stud = .5-k-vec2(.115,.12);
      vec3 o = mix(c*vec3(.14,.145,.15), c, 1.-smoothstep(-aa,aa,max(frame.x,frame.y)));
      o = mix(o, c*vec3(.2,.37,.33), 1.-smoothstep(-aa,aa,max(panel.x,panel.y)));
      o = mix(o, c*vec3(.86,.56,.16), 1.-smoothstep(-aa,aa,max(stud.x,stud.y)));
      float seam = 1.-smoothstep(.002,.006+px*3.,.5-max(k.x,k.y));
      float far = smoothstep(.028,.1,px);
      o *= 1.-.4*seam*(1.-far);
      c = mix(o, c*vec3(.49,.53,.47), far)*(1.+worn*.17*(1.-far)+micro.a*.2);
      sRough = .37+.2*micro.a; reliefMM = .3*micro.a-.9*seam;
    }
    else if (id == 33) {
      // A worn Persian rug. The pattern is mirrored about both its middles and framed by borders that follow its edges.
      vec2 h = abs(vEdge.zw), a = abs(f), in2 = h-a;
      float e = min(in2.x,in2.y), along = in2.x < in2.y ? f.y : f.x, soft = .012+px;
      vec3 rust = vec3(.30,.075,.035), cream = vec3(.5,.41,.29), navy = vec3(.035,.05,.085);
      vec3 field = mix(c,cream,.42);
      vec3 o = field*(.84+.32*grain(q*1.9));
      // small flowers scattered on a trellis of thin stems
      vec2 id = floor(a/.155+.5), cell = a/.155-id; cell.x += .16*sin(id.y*2.1); float r = length(cell), th = atan(cell.y,cell.x), pick = fract(sin(dot(id,vec2(12.99,78.2)))*4375.5);
      float vine = abs(sin(a.x*20.+1.7*sin(a.y*15.))*cos(a.y*19.+1.7*sin(a.x*13.)));
      o = mix(o, mix(navy,c*.5,.5), .5*(1.-smoothstep(.05,.1+px*7.,vine)));
      o = mix(o, pick < .45 ? rust*1.35 : pick < .8 ? navy*1.6 : cream*1.12, .86*(1.-smoothstep(-.03,.03+px*7.,r-.2-.07*cos(th*(pick < .5 ? 4. : 6.)))));
      o = mix(o, pick < .45 ? cream : rust*1.2, .9*(1.-smoothstep(-.03,.03+px*7.,r-.075)));
      // the medallion, its rings scalloped, and a quarter of another in each corner
      for (int i = 0; i < 2; i++) {
        vec2 m = i == 0 ? a : in2-.34; float R = i == 0 ? min(h.x,h.y)*.62 : min(h.x,h.y)*.5, w = atan(m.y*.82,m.x), l = length(m*vec2(1.,.82)*(i == 0 ? vec2(h.y/max(h.x,h.y),h.x/max(h.x,h.y))*1.2 : vec2(1.)))/R-.055*abs(cos(w*8.));
        if (l < 1.) {
          vec3 g = l < .3 ? cream : l < .58 ? mix(navy,c,.35) : rust; float ring = min(abs(l-.3),min(abs(l-.58),abs(l-.97)));
          float leaf = sin(w*16.)*sin(l*26.); g = mix(g, l < .58 ? rust*1.25 : cream*.9, .75*smoothstep(.35-px*9.,.6+px*9.,leaf));
          o = mix(g, l < .5 ? navy : cream, 1.-smoothstep(.012,.03+px*2.,ring));
        }
      }
      if (e < .34) {
        vec2 b = vec2(fract(along/.27)-.5,(e-.18)/.27); float l = length(b), bt = atan(b.y,b.x);
        vec3 band = rust;
        band = mix(band, navy, 1.-smoothstep(-.02,.02+px*2.,l-.29-.07*cos(bt*4.)));
        band = mix(band, cream, 1.-smoothstep(-.02,.02+px*2.,l-.13-.05*cos(bt*8.)));
        float guard = min(abs(e-.055),abs(e-.315));
        band = mix(band, cream*.92, 1.-smoothstep(.012,.012+soft,guard));
        o = mix(band, navy, 1.-smoothstep(.03,.03+soft,e));
      }
      float worn = smoothstep(.36,.72,.55*grain(q*1.7+3.)+.27*grain(q*9.)+.18*grain(q*37.));
      o = mix(mix(o,vec3(dot(o,vec3(.3,.59,.11))),.2), vec3(.36,.315,.25), .1+worn*.58);
      c = mix(o, mix(c,rust,.42)*.9+cream*.1, smoothstep(.05,.18,px)*.8);
      c *= 1.+micro.r*.4+micro.a*.24;
      reliefMM = micro.r*2.; sRough = .93;
    }
    else if (id == 34) {
      // Chevron table tops: strips of light and dark timber meeting in points, inside a plain edge.
      vec2 in2 = abs(vEdge.zw)-abs(f); float e = min(in2.x,in2.y);
      float v = f.y/.25, half_ = fract(v)-.5, z = f.x+abs(half_)*.25*1.05;
      float strip = floor(z/.052), side = floor(v)*2.+step(0.,half_), n = hash31(vec3(strip,side,3.+floor(sd)));
      float tone = mod(strip,2.) < .5 ? .52 : 1.18;
      float seam = 1.-smoothstep(.0,.0016+px,min(min(fract(z/.052),1.-fract(z/.052))*.052*.69,min(abs(half_),.5-abs(half_))*.25));
      float g = grain(vec3((f.x-half_*.25)*2.6,(f.x+half_*.25)*44.,n*17.))-.5;
      vec3 o = c*mix(1.,tone*(.8+.42*n),1.-smoothstep(.02,.07,px))*(1.+.36*g*mid)*(1.-.4*seam*mid);
      c = e < .035 && vEdge.z != 0. ? c*(.62+.3*g*mid) : o;
      reliefMM = .3*g-.7*seam; sRough = .27+.1*g+.08*micro.a;
    }
    else if (id == 36) {
      // sheet flooring, scuffed by years of feet: a dull sheen, never a mirror
      float a = grain(vWo*.8), b = grain(vWo*vec3(5.,5.,17.));
      c *= 1.+(a-.5)*.16+(b-.5)*.1+micro.a*.16; sRough = .4+.2*a+.1*b+.1*micro.a; reliefMM = .22*micro.r;
    }
    else if (id == 37) {
      // brick paving laid herringbone: every brick twice as long as it's wide, worn and mossy between
      vec2 p = vec2(q.x+q.z,q.z-q.x)*.7071/.115, cell = floor(p), u = p-cell; float k = mod(cell.x-cell.y,4.); bool across = k < 1.5;
      if (k > .5 && k < 1.5) { cell.x -= 1.; u.x += 1.; } else if (k > 1.5 && k < 2.5) { cell.y -= 1.; u.y += 1.; }
      vec2 e = min(u,(across ? vec2(2.,1.) : vec2(1.,2.))-u); float s = hash31(vec3(cell,5.)), s2 = hash31(vec3(cell,9.)), far = smoothstep(.02,.075,px);
      float joint = 1.-smoothstep(.003,.009+px,min(e.x,e.y)*.115+(grain(q*47.)-.5)*.006);
      vec3 tone = s < .3 ? vec3(1.18,.98,.86) : s < .72 ? vec3(1.) : s < .88 ? vec3(.74,.7,.72) : vec3(1.3,1.2,1.05);
      c *= mix(tone*(.86+.3*s2),vec3(1.03,.95,.89),far)*(1.+(grain(q*31.)-.5)*.34*mid);
      c = mix(c,vec3(.115,.112,.082)*(.7+.7*grain(q*6.)),mix(joint*.86,.2,far));
      c *= .74+.44*grain(vWo*1.3)*(.6+.8*grain(vWo*.37));
      sRough = .83+.1*micro.a; reliefMM = micro.a*1.8+micro.r*.7-4.*joint*(1.-far)+1.5*(s2-.5)*(1.-far);
    }
    else if (id == 38) {
      // old bark: deep cracks running up the wood, grey along the ridges between them
      vec3 b = q*vec3(13.,2.7,13.)+grain(q*vec3(2.3,1.4,2.3))*3.4; float ridge = grain(b)*.64+grain(b*2.4)*.36, crack = 1.-smoothstep(.29,.47,ridge);
      c *= .7+.66*ridge; c = mix(c,c*vec3(.33,.29,.27),crack*mid); c *= .82+.36*grain(q*1.6); c = mix(c,vec3(.2,.215,.14),.22*smoothstep(.56,.8,grain(q*2.7+4.)));
      sRough = .95; reliefMM = 11.*ridge;
    }
    else if (id == 39) {
      // Old glazed wall tiles, four and a quarter inches square, straight joints. Rows are counted from the ground, so they carry on level past a window.
      float up = fwidth(q.y); bool side = min(fwidth(f.x-q.y),fwidth(f.x+q.y)) < up*.5; vec2 t = vec2(side ? f.y : f.x,q.y-.24)/.1091, cell = floor(t), u = abs(fract(t)-.5);
      float s = hash31(vec3(cell,floor(sd*7.))), s2 = hash31(vec3(cell,17.)), e = (.5-max(u.x,u.y))*.1091, far = smoothstep(.012,.045,px), joint = (1.-smoothstep(.0007,.0016+px,e))*(1.-far);
      c *= 1.+((s-.5)*.44+(s2 > .9 ? -.17 : 0.))*(1.-far*.6)+micro.a*.12+((grain(q*31.)-.5)*.2+(grain(q*83.)-.5)*.34)*mid; c = mix(c,c*.46+.012,joint*.8); c += c*rim*.35;
      sRough = .2+.16*s2+.5*joint+.1*micro.a; reliefMM = 1.1*smoothstep(.0,.006,e)*(1.-far)-1.4*joint;
    }
    else if (id == 35) {
      // Bricks that were once plastered over: no two the same colour, ragged at their edges, some lime still on them.
      vec3 base = c; float pale = smoothstep(.22,.46,dot(base,vec3(.3,.59,.11))); vec2 t = f/vec2(.238,.085); float row = floor(t.y);
      t.x += .5*mod(row,2.)+.13*(hash31(vec3(row,2.,sd))-.5);
      vec2 h = vec2(.119,.0425)-abs(fract(t)-.5)*vec2(.238,.085);
      float s = hash31(vec3(floor(t),5.)), s2 = hash31(vec3(floor(t),9.));
      float e = min(h.x,h.y)+(grain(q*41.)-.5)*.009, g = 1.-smoothstep(.0026,.0066+px,e), far = smoothstep(.02,.07,px);
      vec3 tone = s < .17 ? vec3(.45,.4,.42) : s < .47 ? vec3(1.2,.9,.72) : s < .78 ? vec3(1.42,1.36,1.24) : vec3(.92,.76,.66);
      tone *= 1.-.45*smoothstep(.5,.78,grain(q*vec3(7.,19.,7.)+s*31.));
      tone = mix(tone*(.82+.36*s2),vec3(1.06,.96,.86),far); c *= mix(tone,vec3(1.,.985,.96)*(.9+.2*s2),pale*.72)*(1.+(grain(q*24.)-.5)*.46*mid);
      vec3 lime = mix(vec3(.41,.345,.255), base*1.16, pale);
      c = mix(c, lime*(.8+.4*grain(q*15.)), mix(g,.2,far));
      c = mix(c, lime*1.05, .34*smoothstep(.52,.82,.6*grain(q*2.3+5.)+.4*grain(q*8.7)));
      sRough = .93; reliefMM = micro.a*4.4+micro.r-5.2*g*(1.-far)+2.6*(s2-.5)*(1.-far);
    }
    if (id == 1 || id == 3 || id == 4 || id == 10 || id == 15) c = mix(vec3(dot(c, vec3(.3, .59, .11))), c, .74);  // cloth, leather and wood are never as strong as paint
    if (vSt.y > 0.) {
      float t = abs(fract(vSt.x+.1)-.5);
      float bevel = smoothstep(.37,.49,t)*(1.-smoothstep(.12,.43,fwidth(vSt.x)));
      reliefMM -= bevel*(id == 1 ? 1.48 : 2.77);
    }
    reliefMM *= 1.-smoothstep(.018,.083,px);
    diffuseColor.rgb = max(c, vec3(0.)); }
`
export const BEVEL = /* glsl */`
  // Reconstruct the height gradient on the view-space surface. Use
  // millimetres for heights and clamp transitions between adjacent faces.
  {
    vec3 a = dFdx(-vViewPosition), b = dFdy(-vViewPosition);
    vec3 x = cross(b,normal), y = cross(normal,a);
    float det = dot(a,x);
    vec3 d = (x*dFdx(reliefMM)+y*dFdy(reliefMM))*.001;
    normal = normalize(normal-sign(det)*d/max(max(1e-11,abs(det)),length(d)*3.85));
  }
  if (vEdge.z > 0.) { float px = length(fwidth(vWo)) + 1e-5, b = min(.011, .3 * min(vEdge.z, vEdge.w)); vec2 d = vEdge.zw - abs(vEdge.xy), u1 = dFdx(vEdge.xy), u2 = dFdy(vEdge.xy); vec3 p1 = dFdx(-vViewPosition), p2 = dFdy(-vViewPosition); float s = sign(u1.x * u2.y - u1.y * u2.x); vec3 T = p1 * u2.y - p2 * u1.y, B = p2 * u1.x - p1 * u2.x; vec2 k = (1. - smoothstep(vec2(0.), vec2(max(b, px)), d)) * sign(vEdge.xy) * (1. - smoothstep(b * .8, b * 3., px));
    if (abs(k.x) + abs(k.y) > .001) normal = normalize(normal + s * (normalize(T) * k.x + normalize(B) * k.y) * .85); }
`
// puts all of it into one of three.js' standard materials. head: anything else its fragment shader needs first.
export function surface(sh, { lit, pictures, rainfall }) {
  Object.assign(sh.uniforms, { lit, pictures, rainfall: rainfall || { value: 0 }, fibreMap: { value: microtexture() } })
  sh.fragmentShader = HEAD + sh.fragmentShader.replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nif (sRough >= 0.) roughnessFactor = clamp(sRough,.054,1.);').replace('#include <metalnessmap_fragment>', '#include <metalnessmap_fragment>\nmetalnessFactor = max(metalnessFactor, sMetal);').replace('#include <normal_fragment_maps>', '#include <normal_fragment_maps>' + BEVEL).replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += diffuseColor.rgb * sGlow * lit;')
}

// ---- pictures for the walls. All painted here from scratch: nothing is copied from a venue's own art, only its subject and colours.
let atlas = null
export const PICS = { flow: 0, sea: 1, palm: 2, shapes: 3, face: 4, desert: 5, city: 6, surf: 7, field: 8, poster: 9, contour: 10, citrus: 11, bloom: 12, menu: 13, menu2: 14, dunes: 15 }
export function pictures() {
  if (atlas) return atlas; const S = 512, c = document.createElement('canvas'), x = c.getContext('2d'); c.width = c.height = S * 4; let seed = 7; const r = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 }, R = (a, b) => a + r() * (b - a), any = (L) => L[Math.floor(r() * L.length)]
  const cell = (n, bg, f) => { x.save(); x.translate((n % 4) * S, Math.floor(n / 4) * S); x.beginPath(); x.rect(0, 0, S, S); x.clip(); x.fillStyle = bg; x.fillRect(0, 0, S, S); f(); x.restore() }
  const wave = (y, a, w, p, col, al = 1) => { x.globalAlpha = al; x.fillStyle = col; x.beginPath(); x.moveTo(0, S); for (let i = 0; i <= S; i += 8) x.lineTo(i, y + Math.sin(i / w + p) * a + Math.sin(i / (w * 0.37) + p * 2) * a * 0.35); x.lineTo(S, S); x.fill(); x.globalAlpha = 1 }
  const blob = (u, v, a, b, t, col, al = 1) => { x.globalAlpha = al; x.fillStyle = col; x.beginPath(); x.ellipse(u, v, a, b, t, 0, 6.3); x.fill(); x.globalAlpha = 1 }
  cell(0, '#1d3f86', () => { for (let i = 0; i < 90; i++) { const y = R(0, S), h = y / S, col = h < 0.45 ? any(['#1f4fa8', '#3b7fd0', '#dbe7f2', '#12306e']) : any(['#e79a2e', '#f3c766', '#c65a1c', '#3b7fd0', '#fbe9c0']); x.globalAlpha = R(0.25, 0.7); x.strokeStyle = col; x.lineWidth = R(6, 44); x.lineCap = 'round'; x.beginPath(); x.moveTo(-40, y); x.bezierCurveTo(S * 0.3, y + R(-130, 130), S * 0.65, y + R(-130, 130), S + 40, y + R(-60, 60)); x.stroke() } x.globalAlpha = 1 })
  cell(1, '#dfe9ea', () => { ['#bcd6db', '#8fbdc6', '#5f9fb0', '#3b7f97', '#245f7a'].forEach((k, i) => { wave(170 + i * 62, 16, 44 + i * 9, i * 2.1, k); wave(176 + i * 62, 16, 44 + i * 9, i * 2.1 + 0.12, '#ffffff', 0.16) }) })
  cell(2, '#f3eee1', () => { for (const [u, v, L, t0] of [[256, 500, 330, -1.57], [150, 520, 250, -1.9], [370, 520, 260, -1.2]]) { x.strokeStyle = '#3f5f44'; x.lineWidth = 5; x.beginPath(); x.moveTo(u, v); const ex = u + Math.cos(t0) * L, ey = v + Math.sin(t0) * L; x.lineTo(ex, ey); x.stroke(); for (let i = 3; i < 20; i++) for (const s of [-1, 1]) { const q = i / 20, a = t0 + s * (1.15 - q * 0.5), l = 110 * Math.sin(q * 3) + 18; blob(u + Math.cos(t0) * L * q + Math.cos(a) * l * 0.5, v + Math.sin(t0) * L * q + Math.sin(a) * l * 0.5, l * 0.5, 7, a, any(['#4e7a55', '#6a9468', '#3a6146'])) } } })
  cell(3, '#efe4cf', () => { for (const [k, u, v, a, b, t] of [['#c65b3c', 170, 190, 120, 120, 0], ['#2f4f5d', 340, 330, 150, 86, 0.5], ['#e0a94a', 350, 150, 74, 74, 0], ['#7d8f6d', 160, 380, 96, 60, -0.4], ['#23262a', 260, 262, 30, 30, 0]]) blob(u, v, a, b, t, k, 0.94); x.strokeStyle = '#23262a'; x.lineWidth = 5; x.beginPath(); x.moveTo(60, 470); x.bezierCurveTo(200, 210, 300, 420, 460, 60); x.stroke() })
  cell(4, '#e9e2d4', () => { x.strokeStyle = '#2a2724'; x.lineWidth = 7; x.lineCap = 'round'; x.beginPath(); x.moveTo(210, 90); x.bezierCurveTo(120, 170, 190, 230, 160, 270); x.bezierCurveTo(140, 300, 200, 300, 190, 330); x.bezierCurveTo(200, 370, 180, 420, 260, 420); x.bezierCurveTo(350, 410, 330, 480, 360, 520); x.moveTo(210, 90); x.bezierCurveTo(360, 30, 440, 180, 380, 300); x.moveTo(215, 215); x.quadraticCurveTo(250, 190, 285, 215); x.moveTo(190, 335); x.quadraticCurveTo(225, 350, 250, 332); x.stroke(); blob(390, 130, 54, 54, 0, '#c9805f', 0.8) })
  cell(5, '#f2c79a', () => { blob(360, 130, 44, 44, 0, '#f7e6c4'); ['#d99a78', '#b96f58', '#8a4c49', '#5b3440'].forEach((k, i) => { x.fillStyle = k; x.beginPath(); x.moveTo(0, S); for (let u = 0; u <= S; u += 32) x.lineTo(u, 210 + i * 66 - Math.abs(Math.sin(u * 0.012 + i * 1.7)) * 90 - R(0, 16)); x.lineTo(S, S); x.fill() }) })
  // a line-drawn riverside skyline in gold, for Bangkok
  cell(6, '#efebe2', () => { x.strokeStyle = '#b98f3e'; x.fillStyle = '#b98f3e'; x.lineWidth = 2.5; for (let i = 0; i < 7; i++) { const u = 50 + i * 70, h = [150, 230, 120, 310, 170, 250, 130][i]; x.beginPath(); x.moveTo(u, 430 - h); x.quadraticCurveTo(u + 4, 430 - h * 0.45, u + 30, 430); x.moveTo(u, 430 - h); x.quadraticCurveTo(u - 4, 430 - h * 0.45, u - 30, 430); for (let j = 1; j < 9; j++) { const w = 28 * (j / 9) ** 2; x.moveTo(u - w, 430 - h + (h * j) / 9); x.lineTo(u + w, 430 - h + (h * j) / 9) } x.stroke() } for (let i = 0; i < 9; i++) { x.globalAlpha = 0.5; x.beginPath(); x.moveTo(R(0, 200), 445 + i * 7); x.lineTo(R(260, S), 445 + i * 7); x.stroke() } x.globalAlpha = 1 })
  cell(7, '#cfcdc8', () => { ['#a9a8a4', '#7e7e7b', '#565755', '#2e2f2f'].forEach((k, i) => wave(230 + i * 70, 26 - i * 3, 70 - i * 8, i * 1.4, k)); for (let i = 0; i < 260; i++) blob(R(0, S), 300 + R(-40, 40), R(1, 5), R(1, 3), 0, '#ffffff', 0.5); blob(300, 236, 8, 24, 0.3, '#1c1c1c'); blob(296, 262, 54, 6, -0.12, '#1c1c1c') })
  cell(8, '#a8483a', () => { for (const [y, h, k] of [[40, 190, '#d9784a'], [250, 90, '#e7b06a'], [360, 116, '#6f2b32']]) { for (let i = 0; i < 26; i++) { x.globalAlpha = 0.2; x.fillStyle = k; x.fillRect(34 + R(-8, 8), y + R(-7, 7), S - 68 + R(-8, 8), h) } } x.globalAlpha = 1 })
  cell(9, '#1f4b57', () => { blob(256, 210, 118, 118, 0, '#efb84a'); wave(290, 18, 40, 0.4, '#e8e1cf'); wave(330, 18, 46, 1.9, '#c65b3c'); x.fillStyle = '#f3ecda'; x.font = '900 58px Arial Black, Arial, sans-serif'; x.textAlign = 'center'; x.fillText('SUNDAYS', 256, 460) })
  cell(10, '#e7dfcf', () => { x.strokeStyle = '#6d5a46'; x.lineWidth = 2; for (let i = 1; i < 22; i++) { x.beginPath(); for (let a = 0; a <= 6.3; a += 0.1) { const q = i * 15 * (1 + 0.2 * Math.sin(a * 3 + i * 0.12) + 0.1 * Math.sin(a * 5)); x.lineTo(270 + Math.cos(a) * q, 240 + Math.sin(a) * q) } x.stroke() } })
  cell(11, '#31454a', () => { for (let i = 0; i < 9; i++) { const u = 110 + (i % 3) * 146, v = 110 + Math.floor(i / 3) * 146, k = any(['#f0a52f', '#e8772c', '#d7c93e']); blob(u, v, 60, 60, 0, k); blob(u, v, 51, 51, 0, '#fbe9b8'); for (let j = 0; j < 9; j++) { x.fillStyle = k; x.beginPath(); x.moveTo(u, v); x.arc(u, v, 46, j * 0.698 + 0.06, j * 0.698 + 0.63); x.fill() } } })
  cell(12, '#f5efe6', () => { for (let i = 0; i < 26; i++) { const u = R(60, 450), v = R(50, 360), k = any(['#d9698a', '#e59aa8', '#b8425f', '#f0c06a', '#7f9fc4']); x.strokeStyle = '#6b8a62'; x.lineWidth = 3; x.beginPath(); x.moveTo(u, v); x.quadraticCurveTo(256, 400, 256, 500); x.globalAlpha = 0.45; x.stroke(); x.globalAlpha = 1; for (let j = 0; j < 6; j++) blob(u + Math.cos(j * 1.05) * 15, v + Math.sin(j * 1.05) * 15, 17, 10, j * 1.05, k, 0.85); blob(u, v, 7, 7, 0, '#f6dc8d') } })
  const board = (T) => { x.fillStyle = '#f1eee4'; x.textAlign = 'left'; T.forEach(([t, p], i) => { x.font = i ? '600 27px Georgia, serif' : '900 54px Arial Black, Arial, sans-serif'; x.globalAlpha = i ? 0.86 : 1; x.fillText(t, 44, 84 + i * 48 + (i ? 12 : 0)); if (p) { x.textAlign = 'right'; x.fillText(p, S - 44, 96 + i * 48); x.textAlign = 'left' } }); x.globalAlpha = 1 }
  cell(13, '#22282a', () => board([['BURGERS'], ['House beef', '17'], ['Chicken', '18'], ['Veggie', '16'], ['Fish', '19'], ['Chips', '9'], ['Salads', '15'], ['Shakes', '10']]))
  cell(14, '#262a29', () => board([['COFFEE'], ['Flat white', '5'], ['Long black', '4.5'], ['Cold brew', '6'], ['Chai', '5.5'], ['Bacon & egg roll', '13'], ['Avocado toast', '16'], ['Juices', '9']]))
  cell(15, '#e9d3b4', () => { ['#dfbd92', '#cfa377', '#b98761', '#97684c'].forEach((k, i) => { wave(180 + i * 78, 34, 92 - i * 10, i * 2.3, k); wave(190 + i * 78, 34, 92 - i * 10, i * 2.3 + 0.2, '#fff3dc', 0.14) }) })
  atlas = new THREE.CanvasTexture(c); atlas.colorSpace = THREE.SRGBColorSpace; atlas.anisotropy = 8; return atlas
}
