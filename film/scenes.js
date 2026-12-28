import * as THREE from './assets/three.module.min.js'

const ink = '#09090B',
  paper = '#F5F2EB',
  red = '#E84C22',
  grey = '#aaa9a6',
  green = '#147656'
const serif = 'InstrumentSerif',
  italic = 'italic 400',
  mono = 'GeistMono'
const tau = 2 * Math.PI,
  { sin, cos } = Math
const clamp = (x) => Math.min(1, Math.max(0, x))
const ramp = (x, a, b) => clamp((x - a) / (b - a))
const smooth = (x) => x * x * (3 - 2 * x)
const ease = (x, a, b) => smooth(ramp(x, a, b))
const out = (x) => 1 - (1 - clamp(x)) ** 4
const noise = (i) => Math.abs(sin(i * 78.233 + 4.5) * 43758.5453) % 1
const hud = document.querySelector('#hud'),
  c = hud.getContext('2d')
const gl = document.querySelector('#gl')
const renderer = new THREE.WebGLRenderer({
  canvas: gl,
  antialias: true,
  preserveDrawingBuffer: true,
  powerPreference: 'high-performance',
})
renderer.setPixelRatio(1)
renderer.setClearColor(ink)
const scene = new THREE.Scene(),
  camera = new THREE.PerspectiveCamera(34, 1, 0.05, 80)
let W, H, X, Y, V

function group(parent) {
  const g = new THREE.Group()
  parent.add(g)
  return g
}
function mesh(parent, geo, mat, z = 0) {
  const m = new THREE.Mesh(geo, mat)
  m.position.z = z
  parent.add(m)
  return m
}
function light(color, power, x, y, z) {
  const l = new THREE.DirectionalLight(color, power)
  l.position.set(x, y, z)
  scene.add(l)
  return l
}
scene.add(new THREE.HemisphereLight(0xe2edff, 0x796a60, 1.05))
const key = light(0xd9eaff, 4, -4, 5, 3)
light(0xffe2bd, 2, 4, -2, 4)
light(red, 8, 3, 1, -2)

// Axial machining striations and broad softbox reflections.
const brush = document.createElement('canvas')
brush.width = brush.height = 256
const b = brush.getContext('2d')
for (let i = 0; i < 256; i++) {
  const v = 150 + noise(i) * 100
  b.fillStyle = 'rgb(' + v + ',' + v + ',' + v + ')'
  b.fillRect(0, i, 256, 1)
}
const texture = new THREE.CanvasTexture(brush)
texture.wrapT = THREE.RepeatWrapping
texture.repeat.y = 5
function titanium(color, roughness = 0.32, metalness = 0.86) {
  const mat = new THREE.MeshStandardMaterial({
    color,
    roughness,
    metalness,
    roughnessMap: texture,
    side: THREE.DoubleSide,
  })
  mat.onBeforeCompile = (shader) => {
    shader.fragmentShader = shader.fragmentShader.replace(
      '#include <opaque_fragment>',
      `
      vec3 r = reflect(-normalize(vViewPosition), normal);
      float box = smoothstep(.72,.98,abs(r.x*.82+r.y*.57));
      float strip = smoothstep(.92,.998,abs(r.y*.96-r.x*.28));
      outgoingLight += diffuseColor.rgb*(box*vec3(1.3,1.6,2.)+strip*1.9);
      #include <opaque_fragment>`,
    )
  }
  return mat
}
const body = titanium(0x45474d),
  edge = titanium(0x9c9b97, 0.25, 0.91),
  black = titanium(0x24262b, 0.37)
const flat = (color) => new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide })
const signal = flat(red),
  enamel = flat('#d9d4c9')
const glass = new THREE.MeshPhysicalMaterial({
  color: 0x102034,
  metalness: 0.48,
  roughness: 0.16,
  clearcoat: 1,
  clearcoatRoughness: 0.09,
})
glass.onBeforeCompile = (shader) => {
  shader.fragmentShader = shader.fragmentShader.replace(
    '#include <opaque_fragment>',
    `
    vec3 reflected = reflect(-normalize(vViewPosition), normal);
    float film = dot(reflected,normalize(vec3(.4,.8,.24)));
    outgoingLight += vec3(.055,.12,.17)*smoothstep(.35,.66,film)
      + vec3(.19,.095,.043)*smoothstep(.87,.99,-film);
    #include <opaque_fragment>`,
  )
}
function turn(g, m, points, arc = tau) {
  const geo = new THREE.LatheGeometry(
    points.map(([r, z]) => new THREE.Vector2(r, z)),
    Math.ceil((112 * arc) / tau),
    0,
    arc,
  )
  return mesh(g, geo.rotateX(Math.PI / 2), m)
}
function ring(g, m, r, R, z, d) {
  return turn(g, m, [
    [r, z - d],
    [R - 0.025, z - d],
    [R, z - d + 0.02],
    [R, z - 0.025],
    [R - 0.025, z],
    [r + 0.018, z],
    [r, z - 0.018],
    [r, z - d],
  ])
}
function ticks(g, m, n, r, z, width, length, depth) {
  const inst = new THREE.InstancedMesh(new THREE.BoxGeometry(), m, n)
  const o = new THREE.Object3D()
  for (let i = 0; i < n; i++) {
    const a = (i * tau) / n,
      l = length * (i % 5 || depth > 0.05 ? 1 : 2)
    o.position.set(-sin(a) * (r - l / 2), cos(a) * (r - l / 2), z)
    o.rotation.z = a
    o.scale.set(width, l, depth)
    o.updateMatrix()
    inst.setMatrixAt(i, o.matrix)
  }
  g.add(inst)
}
const rig = group(scene),
  core = group(rig)
ring(core, body, 1.19, 2.05, 0, 0.94)
ring(core, black, 1.24, 2.09, -0.16, 0.49)
ticks(core, body, 144, 2.117, -0.4, 0.047, 0.052, 0.42)
ring(core, edge, 1.86, 2.025, 0.045, 0.09)
ring(core, black, 1.39, 1.85, 0.058, 0.08)
ticks(core, enamel, 120, 1.805, 0.062, 0.012, 0.096, 0.008)
ring(core, signal, 1.348, 1.385, 0.065, 0.07)
ring(core, edge, 1.195, 1.34, 0.09, 0.09)
for (let i = 0; i < 3; i++) {
  turn(
    core,
    edge,
    [
      [1.2, 0.08],
      [1.2, 0.15],
      [1.32, 0.15],
      [1.35, 0.12],
      [1.35, 0.08],
    ],
    1.18,
  ).rotation.z = (i * tau) / 3 - 0.59
}
mesh(core, new THREE.SphereGeometry(0.073, 24, 12), signal, 0.077).position.y = 1.925
const iris = group(rig)
const blades = []
for (let i = 0; i < 9; i++) {
  const pivot = group(iris)
  pivot.rotation.z = (i * tau) / 9
  const shape = new THREE.Shape()
  shape.moveTo(0.32, 0)
  shape.quadraticCurveTo(0.02, 0.78, -1.42, 0.04)
  shape.quadraticCurveTo(-0.82, -0.12, -0.34, -0.92)
  shape.quadraticCurveTo(0.24, -0.78, 0.32, 0)
  const blade = mesh(
    pivot,
    new THREE.ShapeGeometry(shape, 24),
    titanium(0x383b41 + i * 0x030303, 0.36, 0.79),
    -0.04,
  )
  blade.position.x = 1.32
  blade.rotation.x = 0.068
  blades.push(blade)
}
function aperture(open) {
  for (const blade of blades) blade.rotation.z = open * 1.15
  iris.rotation.z = open * 1.38
}
function optic(g, r, z) {
  turn(
    g,
    glass,
    Array.from({ length: 19 }, (_, j) => [(r * j) / 18, z + 0.115 * (1 - (j / 18) ** 2)]),
  )
  for (let i = 0; i < 5; i++) ring(g, black, r + i * 0.049, r + 0.05 + i * 0.049, z + 0.034 * i, 0.075)
}
optic(core, 0.94, -0.54)
// Engraved focal lengths follow the barrel face through the full twist.
function engraving(g, title, h) {
  const face = document.createElement('canvas')
  face.width = face.height = 768
  const ctx = face.getContext('2d')
  ctx.translate(384, 384)
  ctx.font = '500 19px GeistMono'
  ctx.fillStyle = paper
  ctx.textAlign = 'center'
  for (const [j, ch] of Array.from(title).entries()) {
    ctx.save()
    ctx.rotate(Math.PI + (j - title.length / 2) * 0.046)
    ctx.fillText(ch, 0, -284)
    ctx.restore()
  }
  const map = new THREE.CanvasTexture(face)
  map.colorSpace = THREE.SRGBColorSpace
  mesh(
    g,
    new THREE.PlaneGeometry(3.38, 3.38),
    new THREE.MeshBasicMaterial({ map, alphaTest: 0.32 }),
    h + 0.062,
  )
}
const names = ['SiteForge', 'DocVault', 'HumanVoice'],
  focal = [35, 50, 85]
const barrels = names.map((name, i) => {
  const g = group(rig),
    h = 0.99 + i * 0.24
  ring(g, edge, 1.05, 1.31, 0.23, 0.16)
  ring(g, body, 1.04, 1.61, h, 0.79 + i * 0.24)
  ring(g, signal, 1.54, 1.63, 0.31, 0.065)
  ring(g, black, 1.36, 1.665, h - 0.12, h - 0.51)
  ticks(g, body, 120, 1.69, (h + 0.27) / 2, 0.046, 0.06, h - 0.58)
  ring(g, edge, 1.55, 1.64, h + 0.035, 0.075)
  ring(g, black, 1.24, 1.54, h + 0.048, 0.078)
  ticks(g, enamel, 90, 1.506, h + 0.055, 0.013, 0.059, 0.009)
  optic(g, 1, h - 0.14)
  engraving(g, 'LINSANG   /   ' + name.toUpperCase() + '   ·   ' + focal[i] + 'mm', h)
  mesh(g, new THREE.BoxGeometry(0.06, 0.19, 0.014), signal, h + 0.064).position.y = 1.38
  const anchor = group(g)
  anchor.position.set(0, 1.38, h + 0.08)
  return { g, anchor, h }
})
const cloud = new THREE.InstancedMesh(new THREE.OctahedronGeometry(1), body, 280)
cloud.frustumCulled = false
scene.add(cloud)
const node = new THREE.Object3D()
function drift(t) {
  const collapse = ease(t, 1.86, 2.6)
  for (let i = 0; i < 280; i++) {
    const a = i * 2.4 + t * (0.22 + noise(i) * 0.36) + collapse * 1.7
    const r = (2.14 + noise(i + 1) * 5) * (1 - collapse)
    node.position.set(cos(a) * r, sin(a) * r, (noise(i + 2) * 9 - 4) * (1 - collapse))
    node.rotation.set(a, t + i, a * 0.4)
    node.scale.setScalar((0.022 + noise(i + 3) * 0.105) * (1 - collapse))
    node.updateMatrix()
    cloud.setMatrixAt(i, node.matrix)
  }
  cloud.instanceMatrix.needsUpdate = true
}

// Same 64-unit construction as the brand SVG, with Y inverted in world space.
const badge = group(scene)
const theta = Math.asin(22.93 / 28)
for (let i = 0; i < 3; i++) {
  const arc = group(badge)
  arc.rotation.z = (i * tau) / 3
  const band = mesh(arc, new THREE.RingGeometry(24.5, 31.5, 80, 1, Math.PI / 2 - theta, 2 * theta), edge)
  band.position.y = 15.48 - 28 * cos(theta)
}
const disk = new THREE.Shape()
disk.absarc(0, 0, 21, 0, tau)
const slit = new THREE.Path()
slit.moveTo(0, 19)
slit.quadraticCurveTo(-15, 0, 0, -19)
slit.quadraticCurveTo(15, 0, 0, 19)
disk.holes.push(slit)
mesh(badge, new THREE.ShapeGeometry(disk, 64), edge)
const arcPath = new Path2D('M9.07 16.52a28 28 0 0 1 45.86 0')
const diskPath = new Path2D('M32 11a21 21 0 1 1 0 42 21 21 0 1 1 0-42Zm0 2Q17 32 32 51q15-19 0-38Z')
function mark(x, y, size, eye) {
  c.save()
  c.translate(x, y)
  c.scale(size / 64, size / 64)
  c.strokeStyle = c.fillStyle = paper
  c.lineWidth = 7
  for (let i = 0; i < 3; i++) {
    c.save()
    c.rotate((i * tau) / 3)
    c.translate(-32, -32)
    c.stroke(arcPath)
    c.restore()
  }
  c.translate(-32, -32)
  c.fill(diskPath, 'evenodd')
  dot(32, 4, eye * 4, red)
  c.restore()
}
function rect(x, y, w, h, color, r = 0) {
  c.fillStyle = color
  if (!r) c.fillRect(x, y, w, h)
  else {
    c.beginPath()
    c.roundRect(x, y, w, h, r)
    c.fill()
  }
}
function dot(x, y, r, color) {
  c.fillStyle = color
  c.beginPath()
  c.arc(x, y, r, 0, tau)
  c.fill()
}
function line(x, y, u, v, color, w = 1) {
  c.beginPath()
  c.moveTo(x, y)
  c.lineTo(u, v)
  c.strokeStyle = color
  c.lineWidth = w
  c.stroke()
}
function label(
  str,
  x,
  y,
  size,
  color = paper,
  font = 'Geist',
  align = 'left',
  weight = 400,
  max = W * 0.87,
) {
  c.font = weight + ' ' + size + 'px ' + font
  c.fillStyle = color
  c.textAlign = align
  c.fillText(str, x, y, max)
  return Math.min(max, c.measureText(str).width)
}
function layer(alpha, draw) {
  c.save()
  c.globalAlpha *= clamp(alpha)
  draw()
  c.restore()
}
function crop(x, y, w, h, draw) {
  c.save()
  c.beginPath()
  c.rect(x, y, w, h)
  c.clip()
  draw()
  c.restore()
}
function zoom(s, x = X, y = Y) {
  c.translate(x, y)
  c.scale(s, s)
  c.translate(-x, -y)
}
function project(vec3) {
  const p = vec3.clone().project(camera)
  return [(1 + p.x) * X, (1 - p.y) * Y]
}
function hardware(t) {
  const end = t >= 52,
    idx = Math.min(2, Math.floor((t - 6.25) / 2.5))
  const click = 7.5 + idx * 2.5,
    dive = ease(t, 14.5, 15)
  const seat = ease(t, click - 1.25, click - 0.29),
    lock = ease(t, click - 0.29, click)
  const leave = idx === 2 ? 0 : ease(t, click + 0.74, click + 1.25)
  const orbit = ease(t, 5.1, 6.25) * (1 - ease(t, 12.65, 14.55))
  const shut = ease(t, 52, 54.4),
    match = ease(t, 53.35, 54.4)
  const slam = ease(t, 2.25, 2.6) - ease(t, 2.66, 3.94)
  rig.visible = t < 54.15
  cloud.visible = t < 2.6
  if (cloud.visible) drift(t)
  rig.rotation.set(
    end ? 0.38 * (1 - shut) : 0.21 * cos(t * 0.72) * (1 - dive),
    end ? -0.62 * (1 - shut) : 0.59 * cos(t * 0.69) * (1 - orbit) - orbit * (0.99 + 0.16 * sin(t * 2.5)),
    end ? 1.58 * (1 - shut) : 0.17 * sin(t * 1.47) - 0.42 * slam,
  )
  rig.position.set(0, 0, 0)
  const irisOpen = (0.68 + 0.24 * sin(t * 2)) * (1 - slam)
  aperture(end ? 1 - ease(t, 52.1, 53.94) : irisOpen)
  for (const [i, { g }] of barrels.entries()) {
    g.visible = !end && i === idx
    g.position.z = (V ? 7.1 : 8.3) * (1 - seat + leave)
    g.rotation.z = ((lock - 1 - leave) * Math.PI) / 6
  }
  const distance = end
    ? 5.45 + shut * 4.2
    : 8.7 + 1.25 * cos(t * 1.34) - 2.1 * slam + 2.05 * orbit - 6.55 * dive
  const d = distance * (V ? 1.34 : 1)
  const azimuth = end ? 0.14 * (1 - shut) : 0.13 * sin(t * 1.16) * (1 - dive)
  camera.position.set(d * sin(azimuth), 0, d * cos(azimuth))
  camera.lookAt(0, 0, 0)
  rig.position.x = V ? 0 : orbit * 0.92
  rig.position.y = V && !end ? 0.33 : 0
  key.position.x = sin(t * 1.55) * 5
  badge.visible = end && t > 53.35 && t < 54.4
  const radius = (137.5 * (d - 0.21) * Math.tan((camera.fov * tau) / 720)) / Y
  badge.scale.setScalar(((2.06 + (radius - 2.06) * match) * ease(t, 53.35, 53.84)) / 32)
  badge.rotation.z = (1 - match) * 1.4
  badge.position.z = 0.21 + 1.18 * (1 - match)
  if (end) rig.scale.setScalar(1 - ease(t, 53.58, 54.16) * 0.998)
  else rig.scale.setScalar(1)
  renderer.render(scene, camera)
  if (end) {
    layer(match * 0.58, () => rect(0, 0, W, H, ink))
    return
  }
  if (idx < 0) {
    layer(1 - ease(t, 1.97, 2.53), () => {
      const p = out((t + 0.08) * 0.77)
      label('1.7 billion', W * 0.076, H * 0.804 + 45 * (1 - p), V ? 153 : 135, paper, serif)
      label('PARAMETERS', W * 0.08, H * 0.804 + 65, 30, paper, mono)
    })
    const a = ease(t, 2.6, 3.17) - ease(t, 5.55, 6.23)
    layer(a, () => {
      const y = V ? H * 0.78 : H * 0.84
      label('One core.', W * 0.074, y + 34 * (1 - a), V ? 156 : 139, paper, serif)
      label('LFM3-1.7B  ·  1.05 GB', W * 0.08, y + 70, 30, paper, mono)
    })
  } else {
    const [px, py] = project(barrels[idx].anchor.getWorldPosition(new THREE.Vector3()))
    const x = V ? W * 0.09 : W * 0.075,
      y = V ? H * 0.806 : H * 0.68
    const alpha =
      ease(t, click - 0.74, click - 0.39) *
      (1 - ease(t, click + 0.74, click + 1.08) * (idx === 2 ? 0 : 1)) *
      (1 - ease(t, 13.71, 14.41))
    layer(alpha, () => {
      const mid = x + (V ? 600 : 380)
      line(px, py, mid, y - 104, '#efeae2b0', 1.6)
      line(mid, y - 104, x, y - 104, paper, 1.5)
      dot(px, py, 7, red)
      label(names[idx], x, y + 24 * (1 - alpha), V ? 136 : 95, paper, serif)
      label(
        focal[idx] + 'mm   /   ' + (t >= click ? 'LOCKED' : 'MOUNTING'),
        x,
        y + 57,
        28,
        lock === 1 ? red : paper,
        mono,
      )
    })
  }
  layer(1 - dive, () => {
    label('LINSANG   /   01', W * 0.065, H * 0.103, 24, paper, mono)
    dot(W * 0.925, H * 0.095, 6 + 2 * cos((t * tau * 118) / 60), red)
  })
}
function header(name, n, t, start, light = false) {
  const x = 0.076 * W,
    y = H * 0.105,
    color = light ? ink : paper
  label(name, x, y + 25 * (1 - out((t - start) * 2)), V ? 76 : 60, color, serif)
  label(n, W - x, y - 6, 25, color, mono, 'right')
  line(x, y + 37, W - x, y + 37, light ? '#bcb8ae' : '#48484c')
  rect(x, y + 35, (W - 2 * x) * ramp(t, start, start + 5.5), 4, red)
}
function site(t) {
  const p = ease(t, 18.47, 19.37),
    show = Number(t >= 15.59)
  const x = W * 0.076,
    y = V ? 390 : 242,
    w = V ? W - 2 * x : 1010,
    h = V ? 834 : 660
  header('SiteForge', '01   /   35mm', t, 15)
  zoom(0.97 + 0.044 * ramp(t, 15, 20.5))
  rect(x - 2, y - 2, w + 4, h + 4, '#48484c', 15)
  rect(x, y, w, h, ink, 14)
  layer(p, () => rect(x, y, w, h, paper, 14))
  const fg = p > 0.48 ? ink : paper
  label('Forma', x + 47, y + 75, 40, fg, serif)
  label('Index       Studio       Contact', x + w - 44, y + 69, 22, fg, 'Geist', 'right')
  line(x + 43, y + 106, x + w - 43, y + 106, '#898989')
  crop(x, y + 110, w, h - 112, () => {
    c.save()
    c.translate(x + w * 0.88, y + h * 0.74)
    c.rotate(-0.54 + t * 0.12)
    for (let i = 0; i < 32; i++) {
      c.rotate(0.054)
      c.strokeStyle = red
      c.lineWidth = 3.5
      c.beginPath()
      c.ellipse(0, 0, 104 + i * 2, 324, 0, 0, tau)
      c.stroke()
    }
    c.restore()
    label('Objects in', x + 44, y + 315, 132, fg, serif)
    label('motion.', x + 44, y + 445, 142, fg, serif, 'left', italic)
    label('View collection   ↗', x + 54, y + h - 78, 28, fg)
  })
  const ax = V ? x : x + w + 78,
    ay = V ? y + h + 128 : y + 144
  label('route_probe', ax, ay, 28, grey, mono)
  label((99.98 * ease(t, 17.85, 18.38)).toFixed(2) + '%', ax, ay + 112, 100, paper, serif)
  label('DeltaLock', ax, ay + 215, 34, paper, 'Geist', 'left', 500)
  rect(ax - 9, ay + 256, 397 * ease(t, 18.21, 18.54), 65, red, 5)
  label(p || t > 18.3 ? '"mode": "light"' : '"mode": "dark"', ax + 10, ay + 300, 32, paper, mono)
  const bx = X - (V ? 441 : 520),
    by = V ? 270 : 176
  const open = show * (1 - ease(t, 18.76, 19.25))
  layer(open, () => {
    zoom(0.94 + 0.06 * open, X, by + 56)
    c.shadowBlur = 40
    c.shadowColor = '#0009'
    rect(bx, by, 2 * (X - bx), 113, '#2a2a2e', 16)
    c.shadowBlur = 0
    const text = 'Switch hero to warm paper'.slice(0, Math.floor(ramp(t, 16.2, 18) * 25))
    const len = label(text, bx + 41, by + 72, 37, paper)
    if (cos(t * 13) > -0.42) rect(bx + 44 + len, by + 34, 3, 48, red)
    label('0 ms', W - bx - 33, by + 69, 26, grey, mono, 'right')
  })
  const u = ease(t, 15, 15.59),
    v = ease(t, 16, 18.84)
  const mx = x + 114 + (X - x - 240) * u + v * (ax - X + 552),
    my = y + h - 165 + (by - y - h + 235) * u + v * (ay + 281 - by)
  c.translate(mx, my)
  const arrow = new Path2D('M0 0L10 43L19 30L37 29Z')
  c.strokeStyle = ink
  c.lineWidth = 6
  c.stroke(arrow)
  c.fillStyle = paper
  c.fill(arrow)
  layer(1 - ease(t, 16.1, 16.48), () => {
    rect(38, 26, 208, 59, paper, 8)
    label('Alt+Space', 142, 66, 29, ink, mono, 'center')
  })
}

function receipt(t) {
  header('DocVault', '02   /   50mm', t, 20.5, true)
  const scan = ramp(t, 20.8, 23.6),
    a = -0.083 + 0.047 * scan
  const x = V ? X : 515,
    y = (V ? 676 : 595) + 22 * cos(t * 1.54)
  const left = V ? 127 : 1030,
    right = V ? 953 : 1750,
    top = V ? 1255 : 346
  const prices = ['$36.00', '$25.00', '$6.10', '$67.10']
  const items = ['Oak board', 'Walnut trim', 'Sales tax', 'Total']
  const beam = -301 + scan * 602
  c.save()
  c.translate(x, y)
  c.rotate(a)
  c.shadowColor = '#35261838'
  c.shadowBlur = 47
  c.shadowOffsetY = 17
  rect(-319, -338, 638, 676, '#fffdf6')
  c.shadowColor = 'transparent'
  for (let i = 0; i < 58; i++) dot(-315 + 11 * i, 338, 5.6, paper)
  label('Northwind Timber Co.', 0, -224, 55, ink, serif, 'center')
  label('RECEIPT    /    00482', 0, -162, 24, ink, mono, 'center')
  c.setLineDash([8, 8])
  for (const row of [-105, 149]) line(-264, row, 264, row, grey, 2)
  c.setLineDash([])
  for (let i = 0; i < 4; i++) {
    const v = -39 + i * 84
    label(items[i], -260, v, 33, ink, mono)
    label(prices[i], 260, v, 33, beam > v ? '#bfbcb3' : ink, mono, 'right')
  }
  layer(ease(t, 20.7, 20.91) * (1 - ease(t, 23.6, 23.85)), () => {
    const glow = c.createLinearGradient(0, beam - 88, 0, beam)
    glow.addColorStop(0, '#e84c2200')
    glow.addColorStop(1, '#e84c2244')
    rect(-319, beam - 88, 638, 88, glow)
    c.shadowColor = red
    c.shadowBlur = 16
    c.shadowOffsetY = 0
    rect(-344, beam - 3, 688, 6, red)
  })
  c.restore()
  label('Ledger', left, top - 86, 64, ink, serif)
  for (let i = 0; i < 4; i++) {
    const v = -39 + i * 84,
      dest = top + i * 94
    const p = ease(t, 20.8 + ((v + 301) / 602) * 2.8, 21.42 + ((v + 301) / 602) * 2.8)
    line(left, dest + 27, right, dest + 27, '#b9b6ae', 1.5)
    label(items[i], left, dest, 34, ink)
    if (p > 0) {
      const u = 1 - p
      const sx = x + 260 * cos(a) - v * sin(a),
        sy = y + 260 * sin(a) + v * cos(a)
      // Quadratic flight from the rotated price baseline to the ledger.
      const cx = (sx + right) / 2 + (V ? 100 : 82),
        cy = (sy + dest) / 2 - (V ? 120 : 350)
      label(
        prices[i],
        sx * u * u + 2 * u * p * cx + right * p * p,
        sy * u * u + 2 * u * p * cy + dest * p * p,
        33 + 9 * p,
        p === 1 ? ink : red,
        mono,
        'right',
        500,
      )
    }
  }
  const stamp = out((t - 23.94) * 2.9)
  layer(stamp, () => {
    c.translate((left + right) / 2, top + 417)
    c.rotate(-0.043)
    c.scale(1.45 - 0.45 * stamp, 1.45 - 0.45 * stamp)
    c.strokeStyle = green
    c.lineWidth = 4
    c.strokeRect(-273, -52, 546, 104)
    label('✓  0¢ drift · 98.0%', 0, 14, 40, green, mono, 'center', 500)
  })
}

function voice(t) {
  header('HumanVoice', '03   /   85mm', t, 25.5)
  const raw = V
    ? [
        "<think>Here's a",
        'banger!</think> 🚀',
        'Supercharge your',
        'workflow with',
        '#LocalAI #EdgeAI',
        '— pure magic!!',
      ]
    : [
        "<think>Here's a banger!</think> 🚀",
        'Supercharge your workflow with',
        '#LocalAI #EdgeAI — pure magic!!',
      ]
  const clean = V
    ? [
        'I started a draft',
        'on the train and',
        'finished it on the',
        'platform. The model',
        'ran on the CPU',
        'the whole way.',
      ]
    : [
        'I started a draft on the train and',
        'finished it on the platform. The',
        'model ran on the CPU the whole way.',
      ]
  const p = ramp(t, 26.8, 29),
    x = W * 0.076,
    blade = x - 24 + (W - 2 * x + 48) * p
  const y = V ? 547 : 389,
    dy = V ? 144 : 142
  zoom(0.973 + 0.054 * ramp(t, 25.5, 31))
  crop(0, 0, blade, H, () => {
    clean.forEach((str, i) => label(str, x, y + i * dy, V ? 112 : 110, paper, serif))
  })
  const size = V ? 77 : 76,
    advance = size * 0.6
  raw.forEach((str, i) => {
    Array.from(str).forEach((ch, j) => {
      const u = x + j * advance,
        v = y + i * dy
      const age = ((blade - u - advance * 0.45) / W) * 2.2
      if (age < 0 && ch === '🚀') {
        // Draw the rocket explicitly so the raw line works without system emoji.
        c.save()
        c.translate(u + 21, v - 29)
        c.rotate(0.72)
        c.fillStyle = paper
        c.fill(new Path2D('M0 -38 Q18 -24 13 9 L22 24 9 19 -9 19 -22 24 -13 9 Q-18 -24 0 -38'))
        dot(0, -10, 7, ink)
        c.fillStyle = red
        c.fill(new Path2D('M-7 22 L0 39 7 22Z'))
        c.restore()
      } else if (age < 0) label(ch, u, v, size, i === 0 ? '#9999a1' : paper, mono, 'left', 500)
      else if (ch !== ' ' && age < 0.39) {
        layer(1 - age / 0.39, () => {
          for (let k = 0; k < 27; k++) {
            const id = (i * 100 + j) * 31 + k
            const r = noise(id)
            rect(
              u + r * advance + age * (112 + noise(id + 1) * 453),
              v - noise(id + 2) * size + age * (r - 0.5) * 624 + age * age * 390,
              2 + r * 6,
              3 + r * 4,
              k % 4 ? red : paper,
            )
          }
        })
      }
    })
  })
  layer(ease(t, 26.58, 26.81) * (1 - ease(t, 29, 29.26)), () => {
    c.shadowColor = red
    c.shadowBlur = 25
    rect(blade - 3, y - 140, 6, dy * raw.length + 71, red)
    rect(blade - 1, y - 140, 2, dy * raw.length + 71, '#ffb897')
  })
  ;['TAGS', 'EMOJI', 'HASHTAGS', 'HYPE'].forEach((name, i) => {
    const u = x + i * W * 0.221,
      v = H * 0.844
    const left = 1 - ease(p, 0.11 * i, 0.62 + 0.12 * i)
    label(name, u, v - 68, 23, grey, mono)
    label(String(Math.ceil([2, 1, 2, 3][i] * left)), u, v + 8, 64, paper, mono)
    rect(u, v + 38, W * 0.178, 5, '#343438')
    rect(u, v + 38, W * 0.178 * left, 5, red)
  })
}

function benchmarks(t) {
  const race = t < 37.5,
    patch = t >= 37.5 && t < 41
  const start = race ? 31 : patch ? 37.5 : 41
  const title = race ? 'DocVault 200' : patch ? 'SiteForge Patch' : 'HumanVoice 71'
  header(title, race ? 'LATENCY' : patch ? 'PATCH PASS' : 'HONEST CUT', t, start, patch)
  const color = patch ? ink : paper
  const l = 'Linsang 1.7B',
    q = 'Qwen3-14B',
    g = 'Gemma-4-12B'
  const rows = race
    ? [
        [l, 1.22, 98],
        [q + ' (14.77B)', 7.91, 60],
        [g + ' (11.96B)', 9.14, 76.5],
      ]
    : patch
      ? [
          [l, 90],
          [g, 40],
          [q, 30],
          ['Raw LFM3', 10],
        ]
      : [
          ['Gemma-12B', 100],
          [l + ' v2-clean', 93],
          ['Qwen-14B', 77.5],
          ['Raw LFM3', 2.8],
        ]
  const clock = t < 32.3 ? 1.22 * ramp(t, 31.4, 32.3) : 1.22 + 7.92 * ramp(t, 32.3, 37.09)
  const x = 0.079 * W,
    w = W - 2 * x
  zoom(0.979 + 0.032 * ramp(t, start, race ? 37.5 : patch ? 41 : 44))
  if (race) {
    label(clock.toFixed(2) + ' s', x, V ? 512 : 350, V ? 197 : 158, paper, serif)
    label('ELAPSED', W - x, V ? 505 : 344, 25, grey, mono, 'right')
  }
  rows.forEach(([name, value, score], i) => {
    const accent = name.startsWith(l) ? red : color
    const progress = race ? clamp(clock / value) : out((t - start - 0.107 * i) / 1.21)
    const y = (race ? (V ? 758 : 484) : V ? 502 : 300) + i * (V ? 257 : race ? 182 : 166)
    label(name, x, y, V ? 46 : 48, accent, 'Geist', 'left', 500)
    const stats = race
      ? Math.min(value, clock).toFixed(2) + ' s' + (progress === 1 ? ' · ' + score.toFixed(1) + '%' : '')
      : (progress * value).toFixed(1) + '%'
    label(stats, W - x, y + (V ? 74 : 0), V ? 45 : 47, accent, mono, 'right', 500)
    const by = y + (V ? 115 : 41),
      length = w * (race ? progress : (progress * value) / 100)
    rect(x, by, w, 22, patch ? '#d8d4cc' : '#303035')
    rect(x, by, length, 22, accent)
    if (race) rect(x + length - 2, by - 10, 4, 42, accent)
  })
  const note = race
    ? 'T4   /   Linsang FP16   ·   Qwen and Gemma NF4'
    : patch
      ? 'Full DeltaLock schema supplied to all'
      : '96.2% strict53 win vs raw  ·  0 closed-LLM rows'
  label(note, x, H * 0.926, V ? 30 : 28, patch ? ink : grey, mono)
}
function cuts(t) {
  const i = Math.min(4, Math.floor((t - 44) / 1.5)),
    dt = t - 44 - i * 1.5
  const fg = i % 2 ? paper : ink,
    x = W * 0.076
  const values = ['1,252 MiB', '18.35 tok/s', '3.21×', '0']
  const notes = [
    'Idle laptop RAM · 0 GPU',
    'Intel CPU decode · Offline',
    'PrefixFreeze · 4.64 ms MicroIndex',
    'Cloud APIs · Closed-LLM rows · Critical bugs',
  ]
  const beat = (dt * 118) / 60
  const p = out(dt * 2.2)
  zoom(0.92 + 0.08 * p + 0.036 * dt)
  // Rotating engraved scale with a fixed index.
  c.save()
  c.translate(X, H * 1.27)
  c.rotate(0.22 * dt + 0.29 * p)
  for (let j = 0; j < 240; j++) {
    c.rotate(tau / 240)
    rect(-1, -H * 0.503, 2, j % 5 ? 23 : 55, fg)
  }
  c.restore()
  rect(X - 4, H * 0.736, 8, 86 + 29 * cos(beat * tau), red)
  if (i === 4) {
    const lines = V
      ? ['Bounded craft.', 'Verified in', 'pure Rust.']
      : ['Bounded craft.', 'Verified in pure Rust.']
    lines.forEach((s, j) => {
      const y = Y + (j - (lines.length - 1) / 2) * (V ? 172 : 181)
      crop(0, y - 153, W, 196, () =>
        label(
          s,
          X,
          y + 201 * (1 - out((dt - j * 0.13) * 1.85)),
          V ? 146 : 170,
          fg,
          serif,
          'center',
          italic,
        ),
      )
    })
  } else {
    const size = V ? [221, 211, 360, 540][i] : [424, 399, 470, 522][i]
    const base = H * 0.535
    crop(0, 0, W, base + size * 0.18, () =>
      label(values[i], X, base + (1 - p) * size * 1.24, size, fg, serif, 'center'),
    )
    label(notes[i], X + 130 * (1 - p), H * 0.644, V ? 37 : 46, fg, 'Geist', 'center')
  }
  label('LINSANG   /   V1.0', x, H * 0.124, 24, fg, mono)
  label('0' + (i + 1) + '   —   05', W - x, H * 0.124, 24, fg, mono, 'right')
}
function lockup(t) {
  const move = ease(t, 54.4, 55.74),
    eye = out((t - 55.6) * 4)
  const s = 1 + 0.031 * ramp(t, 55.6, 60)
  zoom(s)
  mark(X, Y - move * (V ? 348 : 213), 275 - 67 * move, eye)
  layer(ease(t, 55.03, 55.9), () => {
    const y = Y + (V ? 43 : 109) + 46 * (1 - move)
    label('Linsang', X, y, V ? 252 : 213, paper, serif, 'center')
    label('v1.0', X + (V ? 349 : 330), y - (V ? 145 : 126), 31, red, mono)
    label('Twarga AI Labs', X, y + (V ? 146 : 107), V ? 53 : 42, paper, 'Geist', 'center', 500)
  })
  layer(ease(t, 55.81, 56.64), () =>
    label('MIT OR Apache-2.0 · github.com/Twarga/linsang', X, H * 0.882, 30, grey, mono, 'center'),
  )
  layer(ease(t, 59.2, 60), () => rect(-W, -H, 3 * W, 3 * H, 'black'))
}

export function setFrame(t, aspect = '16x9') {
  const vertical = aspect === '9x16'
  if (V !== vertical) {
    V = vertical
    W = hud.width = V ? 1080 : 1920
    H = hud.height = V ? 1920 : 1080
    X = W / 2
    Y = H / 2
    camera.aspect = W / H
    camera.fov = V ? 48 : 34
    camera.updateProjectionMatrix()
    renderer.setSize(W, H, false)
  }
  c.clearRect(0, 0, W, H)
  c.save()
  const physical = t < 15 || (t >= 52 && t < 54.4)
  gl.style.visibility = physical ? 'visible' : 'hidden'
  if (physical) hardware(t)
  else {
    const bone =
      (t >= 20.5 && t < 25.5) ||
      (t >= 37.5 && t < 41) ||
      (t >= 44 && t < 52 && Math.floor((t - 44) / 1.5) % 2 === 0)
    rect(0, 0, W, H, bone ? paper : ink)
    if (t < 20.5) site(t)
    else if (t < 25.5) receipt(t)
    else if (t < 31) voice(t)
    else if (t < 44) benchmarks(t)
    else if (t < 52) cuts(t)
    else lockup(t)
  }
  c.restore()
}
renderer.compile(scene, camera)
