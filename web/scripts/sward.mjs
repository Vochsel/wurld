// The archived landscape shares one Turf field between the ground fragment
// shader and the blade vertex shader. Use the same noise samples for both so
// patches of ripening grass survive the transition to the ground texture.
function turf(replace) {
  replace('float fill, tear, stand, moisture;', 'float fill, tear, stand, moisture, tussock, ripe;')
  replace('s.tone*=mix(vec3(1.),damp,uWet);', /* glsl */ `
  float crown=.44*tuft.r+.27*grass.a+.19*tip.r+.1*land.g;
  s.tussock=smoothstep(.34,.71,crown);
  float cured=.38*land.a+.31*grass.r+.2*tuft.g+.11*tip.a
    +.12*s.dry+.09*(.5-s.moisture)-.08*moist;
  s.ripe=smoothstep(.43,.71,cured)*(1.-.63*uWet);
  float rough=crop*(1.-.55*lawn);
  vec3 hay=mix(vec3(.117,.11,.042),vec3(.204,.16,.064),s.tussock);
  s.tone*=mix(vec3(1.),mix(vec3(.77,.88,.93),vec3(1.09,1.13,.99),s.tussock),rough);
  s.tone=mix(s.tone,hay,rough*s.ripe*(.25+.13*s.stand));
  s.tone*=mix(vec3(1.),damp,uWet);`)
}

function blades(replace) {
  // Spread the outermost sprays farther at similar draw and vertex costs.
  // The footprints of the individual shoots are filtered in the atlas.
  replace('[0.277, 55,', '[0.378, 74,')
  replace('[0.292, 50,', '[0.389, 66,')
  replace('[0.264, 36,', '[0.326, 44,')
  replace('[0.209, 55,', '[0.287, 74,')

  // Local clusters, a few long stalks and a shared bend down steeper
  // banks. Keep the cut, the worn paths and the wet margins intact.
  replace('tall*=.71+.55*field.stand;', /* glsl */ `
        float rough=1.-cut;
        float crown=field.tussock;
        tall*=mix(.71+.55*field.stand,.64+.48*field.stand+.26*crown,rough);
        tall+=rough*mo.b*(1.-bank)*(.009+crown*crown*(.038+.059*field.stand));`)
  replace('tall*=smoothstep(-.026,.067,sandEdge(db,gn.y));', /* glsl */ `
          float slope=rough*smoothstep(.015,.16,1.-gn.y);
          tall*=1.+slope*(.26+.68*crown)*mo.b;
          tall*=smoothstep(-.026,.067,sandEdge(db,gn.y));`)
  replace('tilt+=kg*mow*.84;', /* glsl */ `
          tilt+=kg*mow*.84;
          tilt+=slope*gn.xz*1.46+rough*vec2(field.middle-.5,field.broad-.5)*2.4;`)
  replace('.94*r3.y+.47*field.thatch', '.94*r3.y+.47*field.thatch+rough*(.21*crown+.17*slope)')

  // Wider spacing at the last ribbon tier opens the canopy to skylight.
  // Reduce self-shadowing and let the thin blades cover a slightly wider
  // pixel footprint as they approach the filtered spray tier.
  replace('float shortTip=max(mat,slick*smoothstep(1.81,4.84,away));', /* glsl */ `
          float openStem=rough*(.17+.32*smoothstep(1.4,5.5,away));
          float shortTip=max(openStem,max(mat,slick*smoothstep(1.81,4.84,away)));`)
  replace('float basal=mix(.42,.489+.29*kg,cut);', 'float basal=mix(.562,.489+.29*kg,cut);')
  replace(
    '*(1.+.37*stray)*taper;',
    '*(1.+.37*stray)*taper*(1.+rough*${digits(Math.max(0, Math.min(0.46, (cell - 0.013) * 31)))});',
  )
  replace('vC=mix(vC,bedTone,mat*.86);', /* glsl */ `
          // Dry from the tips down, leaving the base of the leaf green.
          float age=rough*(.21+.56*field.ripe+.21*slope)*smoothstep(.27,.91,r3.x);
          float drying=age*smoothstep(.67-.38*age,.99,t);
          vC*=1.+rough*(.13+.19*t*t);
          vC=mix(vC,vec3(.352,.265,.106)*mix(.39,1.,vis.b),drying);
          vC=mix(vC,bedTone,mat*(.86+.14*rough));`)

  // The two sides of a transition use the same world-space perturbation.
  // 0.652 / 1.08 > 0.6, the CPU's conservative inner culling distance.
  replace('float fade=smoothstep(${digits(radius * 0.652)},${digits(radius)},away);', /* glsl */ `
        float band=away*(1.+.08*(1.-crown));
        float fade=smoothstep(\${digits(radius * 0.652)},\${digits(radius)},band);`)
  replace('${digits(inner)},away);', '${digits(inner)},band);')
  replace('tall*=1.-smoothstep(.0,1.,fade*1.82-.82*r4.x);', `
        \${bunch ? 'tall*=step(.0001,1.-fade);' : 'tall*=smoothstep(.0,.32,1.-fade-.68*r4.x);'}`)
  replace('width=min(${digits(cell * 0.559)},.005+.608*tall)*(.76+.44*r4.x);', /* glsl */ `
            float halfSpan=.005+.608*tall+rough*(.31*tall+\${digits(cell * 0.18)});
            width=min(\${digits(cell * 0.662)},halfSpan)*(.78+.4*r4.x);`)
  replace('vFan=vec4(side*.5+.5,t,stamp,view);', /* glsl */ `
            // Preserve the silhouette while reducing optical coverage.
            float pastureView=smoothstep(.21,2.14,tall*focal)*(.76+.24*edge)*(.88+.12*detail);
            view=mix(view,pastureView,rough)*(1.-fade);
            vFan=vec4(side*.5+.5,t,stamp,view);`)
}

function fans(replace) {
  // Retain low, filtered coverage at grazing angles. Close the occasional
  // gaps in uncut sprays with slightly denser, finer curving leaves.
  replace('23 + Math.floor(14 * r())', '(k < 8 ? 23 : 37) + Math.floor(14 * r())')
  replace('lawn ? 1 : 1.18', 'lawn ? 1 : 0.91')
  replace('lawn ? 0.294 : 0.478', 'lawn ? 0.294 : 0.59')
  replace('if(alpha*vFan.w<.109+pixel*.68)discard;', 'if(alpha*vFan.w<=.014+pixel*.91)discard;')
}

// Bind only to these three archived modules and fail loudly if any hook
// moves. This transform runs once in the isolated Explore build.
export function swardPass() {
  const hooks = new Map([
    ['grass.js', blades],
    ['turf.js', turf],
    ['plants/fans.js', fans],
  ])
  return {
    name: 'wurld-sward',
    transform(code, id) {
      const path = id.split('/legacy/src/engine/')[1]
      const patch = hooks.get(path)
      if (!patch) return
      patch((match, next) => {
        if (code.split(match).length !== 2) this.error('Expected exactly one ' + match + ' in ' + id)
        code = code.replace(match, () => next)
      })
      return code
    },
  }
}
