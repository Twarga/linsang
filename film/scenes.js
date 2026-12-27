'use strict';

function createFilm(canvas, images, cue) {
  const ctx = canvas.getContext('2d', { alpha: false });
  const black = '#0B0B0A', paper = '#FAF8F4', ink = '#141413';
  const ivory = '#EFE9DE', ember = '#D9643A', ash = '#B6B2A9';
  const sans = '"Adwaita Sans", "Liberation Sans", sans-serif';
  const mono = '"JetBrainsMono Nerd Font Mono", "Adwaita Mono", monospace';
  let w, h, portrait, margin, width, t;

  const clamp = x => Math.max(0, Math.min(1, x));
  const phase = (start, duration) => clamp((t - start) / duration);
  const cubic = (a, b, u) => 3*u*(1-u)*((1-u)*a + u*b) + u*u*u;
  // Invert the time component of cubic-bezier(.22,.04,.18,1).
  function ease(x) {
    if (x <= 0 || x >= 1) return clamp(x);
    let lo = 0, hi = 1;
    for (let i = 0; i < 18; i++) {
      const u = (lo + hi) / 2;
      if (cubic(.22, .18, u) < x) lo = u;
      else hi = u;
    }
    return cubic(.04, 1, (lo + hi) / 2);
  }
  const rise = (start, duration = .65) => ease(phase(start, duration));
  function layer(alpha, draw) {
    if (alpha <= 0) return;
    ctx.save();
    ctx.globalAlpha *= clamp(alpha);
    draw();
    ctx.restore();
  }
  function rect(x, y, a, b, color) {
    ctx.fillStyle = color;
    ctx.fillRect(x, y, a, b);
  }
  function line(x, y, endX, endY, color, weight = 2) {
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(endX, endY);
    ctx.lineWidth = weight;
    ctx.strokeStyle = color;
    ctx.stroke();
  }
  function dot(x, y, r, color) {
    ctx.beginPath();
    ctx.arc(x, y, r, 0, 2*Math.PI);
    ctx.fillStyle = color;
    ctx.fill();
  }
  function type(str, x, y, size, color = ivory, max = width, align = 'left', face = sans, weight = 500) {
    ctx.textAlign = align;
    ctx.fillStyle = color;
    ctx.font = weight + ' ' + size + 'px ' + face;
    const measured = ctx.measureText(str).width;
    if (measured > max) ctx.font = weight + ' ' + (size * max / measured) + 'px ' + face;
    ctx.fillText(str, x, y);
  }
  const code = (s, x, y, size, color = ash, max = width, align = 'left') =>
    type(s, x, y, size, color, max, align, mono, 400);
  const center = (s, y, size, color = ivory) => type(s, w/2, y, size, color, width, 'center');

  // One seeded silver-grain tile. Only the sampling origin changes per frame.
  const tile = document.createElement('canvas');
  tile.width = tile.height = 256;
  const off = tile.getContext('2d');
  const pixels = off.createImageData(256, 256);
  let seed = 1947;
  for (let i = 0; i < pixels.data.length; i += 4) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    pixels.data[i] = pixels.data[i+1] = pixels.data[i+2] = seed >>> 24;
    pixels.data[i+3] = 255;
  }
  off.putImageData(pixels, 0, 0);
  const grain = ctx.createPattern(tile, 'repeat');
  function opening() {
    const p = phase(0, 4);
    const scale = (portrait ? .87 : 1) * (1 + .07*p);
    const height = portrait ? 910 : w/2.39;
    const top = (h-height)/2;
    layer(1, () => {
      ctx.beginPath();
      ctx.rect(0, top, w, height);
      ctx.clip();
      ctx.drawImage(images.humanist_laptop, portrait ? w/2-1290*scale : 1080*(1-scale),
        h/2-540*scale, 1920*scale, 1080*scale);
      const frame = Math.round(t*60);
      layer(.038, () => {
        ctx.translate(-(frame*73 % 256), -(frame*131 % 256));
        rect(0, 0, w+256, h+256, grain);
      });
    });
    layer(rise(.48, 1.1) * (1-phase(3.65, .35)), () => {
      if (portrait) {
        type('What does real', margin, 280, 76);
        type('intelligence weigh?', margin, 366, 76);
      } else type('What does real intelligence weigh?', margin, top+height-82, 46);
    });
  }
  function title() {
    const start = cue.title_drop;
    const p = rise(start, .62), open = rise(start+.19, .87);
    const y = portrait ? 1110 : 650;
    line(margin, y, margin+width*p, y, ember, 3);
    layer(open, () => {
      ctx.beginPath();
      ctx.rect(0, y-550*open, w, 550);
      ctx.clip();
      ctx.translate(0, 90*(1-open));
      if (portrait) {
        type('We built', margin, 826, 179);
        type('1 Gigabyte.', margin, 1030, 188);
      } else type('We built 1 Gigabyte.', margin, 563, 186);
    });
    layer(rise(start+.64), () => code('Twarga AI Labs · Linsang v1.0', margin, y+83, portrait ? 40 : 31));
  }

  const lenses = [
    ['35mm', 'SiteForge', 1465, 605, 'DeltaLock rev 4 · score 1.00'],
    ['50mm', 'DocVault', 1568, 350, 'Fixed-point cents · 0¢ drift'],
    ['85mm', 'HumanVoice', 1710, 494, 'v2-clean · 0 hashtags · 0 em-dashes']
  ];
  function mount(x, y, radius, age) {
    const pulse = ease(age/.85);
    layer(1-pulse, () => {
      ctx.translate(x, y);
      ctx.scale(1, .5);
      const r = radius*(1+.48*pulse);
      ctx.beginPath();
      ctx.arc(0, 0, r, 0, 2*Math.PI);
      ctx.strokeStyle = ember;
      ctx.lineWidth = 4;
      ctx.stroke();
      for (let i = 0; i < 48; i++) {
        ctx.rotate(Math.PI/24);
        line(r+5, 0, r+(i%6 ? 13 : 26), 0, ivory, 2);
      }
    });
  }
  function camera() {
    const start = cue.camera_in, p = phase(start, cue.paper_flash_1-start);
    const s = 1+.055*p;
    const x = portrait ? w/2-1345*s : -1480*(s-1);
    const y = (portrait ? 848 : 540)-520*s;
    layer(rise(start, .96), () => {
      ctx.drawImage(images.hero_camera_body, x, y, 1920*s, 1080*s);
      if (portrait) {
        for (const [a,b] of [[y,y+175],[y+1080*s,y+865*s]]) {
          const fade = ctx.createLinearGradient(0,a,0,b);
          fade.addColorStop(0, black);
          fade.addColorStop(1, '#0B0B0A00');
          rect(0, a, w, b-a, fade);
        }
      }
    });
    const base = portrait ? 216 : 341;
    layer(rise(start+.35), () => {
      type('LiquidAI/LFM3-1.7B', margin, base, portrait ? 82 : 67, ivory, portrait ? width : 730);
      code('1.05 GB · Q4_K_M · 0 GPU', margin, base+68, portrait ? 40 : 32);
    });
    const endX = x+1000*s, endY = y+334*s;
    const bendY = base+120;
    const draw = rise(start+.44, 1.25);
    layer(draw, () => {
      const elbow = portrait ? endX : 747;
      line(margin, bendY, margin+(elbow-margin)*clamp(draw*1.6), bendY, ash, 1.5);
      const q = clamp((draw-.625)/.375);
      line(elbow, bendY, elbow+(endX-elbow)*q, bendY+(endY-bendY)*q, ash, 1.5);
      dot(endX, endY, 5*q, ember);
    });
    lenses.forEach(([mm,name,cx,cy], i) => {
      const beat = cue.bayonet_clicks[i];
      if (t < beat) return;
      mount(x+cx*s, y+cy*s, [101,86,104][i]*s, t-beat);
      const a = rise(beat, .43);
      const baseline = portrait ? 1410+i*116 : 600+i*86;
      layer(a, () => {
        const left = margin+28*(1-a);
        code(mm, left, baseline, portrait ? 42 : 33, ember);
        code('· '+name+'.lnsg · 30.7 MiB', left+(portrait ? 130 : 104), baseline,
          portrait ? 42 : 33, ivory, portrait ? width-140 : 643);
      });
    });
  }
  function spread() {
    rect(0, 0, w, h, paper);
    const y = portrait ? 782 : 495;
    dot(margin+12, y-190, 12, ember);
    type('One camera body.', margin, y, portrait ? 106 : 119, ink);
    layer(rise(cue.paper_flash_1+.13, .48), () => {
      if (portrait) {
        type('Interchangeable', margin, y+148, 112, ink);
        type('intelligence.', margin, y+280, 112, ink);
      } else type('Interchangeable intelligence.', margin, y+151, 119, ink);
    });
  }

  function prism() {
    const start = cue.prism_in;
    const s = (portrait ? .93 : 1) + .095*phase(start, 3.5);
    const cy = portrait ? 896 : 540;
    layer(1, () => {
      ctx.translate(w/2, cy);
      ctx.scale(s, s);
      ctx.translate(-960, -540);
      // Expose the glass first, then carry the light through both faces.
      ctx.globalAlpha = .23;
      ctx.drawImage(images.optics_prism, 0, 0);
      ctx.globalAlpha = 1;
      const front = 1930*phase(start, 1.24);
      layer(1, () => {
        ctx.beginPath();
        ctx.rect(0, 0, front, 1080);
        ctx.clip();
        ctx.drawImage(images.optics_prism, 0, 0);
        ctx.globalCompositeOperation = 'screen';
        const energy = .22+.45*Math.exp(-((t-start-1.2)**2)/.35);
        line(0, 540, 802, 540, ember, 5);
        [[480,509,218,362,'#FFDEC0'],[514,544,477,614,'#FFF2D0'],[548,582,730,870,'#EDA34D']]
          .forEach(([a,b,c,d,color],i) => {
            layer(energy*rise(start+.7+i*.09), () => {
              ctx.beginPath();
              ctx.moveTo(1110,a);
              ctx.lineTo(1920,c);
              ctx.lineTo(1920,d);
              ctx.lineTo(1110,b);
              ctx.closePath();
              ctx.fillStyle = color;
              ctx.fill();
            });
          });
      });
    });
    if (portrait) {
      for (const edge of [-1, 1]) {
        const y = cy+edge*540*s;
        const fade = ctx.createLinearGradient(0,y,0,y-edge*140);
        fade.addColorStop(0, black);
        fade.addColorStop(1, '#0B0B0A00');
        rect(0,y,w,-edge*140,fade);
      }
    }
    layer(rise(start+1), () => code('route_probe · 20.6 KB · 10/10 unseen',
      w/2, portrait ? 1570 : 962, portrait ? 42 : 28, ivory, width, 'center'));
  }

  function studio(i) {
    const [mm, name,,, detail] = lenses[i];
    const p = phase(cue.studio_cuts[0], cue.bench_in-cue.studio_cuts[0]);
    const shot = images['studio_'+name.toLowerCase()];
    const size = portrait ? width-18 : 1336;
    const left = (w-size)/2, top = portrait ? 590 : 53;
    const height = size*.625;
    const light = ctx.createRadialGradient(w/2,top+height*.42,0,w/2,top+height*.42,w*.65);
    light.addColorStop(0,'#403B33');
    light.addColorStop(1,black);
    rect(0,0,w,h,light);
    layer(1, () => {
      ctx.translate(w/2,top+height/2);
      const z = 1+.018*p;
      ctx.scale(z,z);
      ctx.translate(-w/2,-top-height/2);
      ctx.beginPath();
      ctx.roundRect(left, top, size, height, 15);
      ctx.shadowColor = '#000B';
      ctx.shadowBlur = 42;
      ctx.shadowOffsetY = 16;
      ctx.fillStyle = black;
      ctx.fill();
      ctx.shadowColor = 'transparent';
      ctx.clip();
      ctx.drawImage(shot,left,top,size,height);
      ctx.strokeStyle = '#FFFFFF42';
      ctx.lineWidth = 3;
      ctx.stroke();
    });
    const labelY = portrait ? 1348 : 994;
    if (portrait) code('Linsang Studio v1.0', left, 462, 38);
    rect(left, labelY-(portrait ? 75 : 35), 5, portrait ? 78 : 37, ember);
    type(mm+' · '+name, left+28, labelY, portrait ? 88 : 46, ivory, portrait ? width-28 : 520);
    layer(rise(cue.studio_cuts[i], .34), () => {
      if (portrait) code(detail,left,labelY+102,42,ivory);
      else code(detail,left+size,labelY-4,31,ash,size-540,'right');
    });
  }

  const charts = [
    {
      title: 'DocVault 200',
      rows: [
        ['Linsang 1.7B',98,'1.22 s'], ['Gemma-4-12B (11.96B)',76.5,'9.14 s'],
        ['Qwen3-14B (14.77B)',60,'7.91 s'], ['Raw LFM3-1.7B',56.5,'']
      ],
      notes: ['Colab T4 · zero-shot NF4 rivals', '196/200 vs 153/200 vs 120/200']
    },
    {
      title: 'SiteForge Patch',
      rows: [
        ['Linsang 1.7B',90,'18/20'], ['Gemma-4-12B',40,'8/20'],
        ['Qwen3-14B',30,'6/20'], ['Raw LFM3-1.7B',10,'2/20']
      ],
      notes: ['Full DeltaLock schema supplied to all']
    },
    {
      title: 'HumanVoice 71', subtitle: 'Zero Closed-LLM Data',
      rows: [
        ['gemma-4-12B',100,''], ['Linsang 1.7B v2-clean',93,''],
        ['Qwen3-14B',77.5,''], ['Raw LFM3-1.7B',2.8,'']
      ],
      notes: ['Linsang · 0.00 hashtags / emojis / em-dashes', '96.2% strict53 win vs raw']
    }
  ];
  function benchmark(i) {
    const { title, subtitle, rows, notes } = charts[i];
    const start = i ? cue.bench_ticks[i] : cue.bench_in;
    const first = portrait ? 533 : 329, step = portrait ? 252 : 151;
    const bar = portrait ? 81 : 44;
    const right = w-margin;
    type(title, margin, portrait ? 231 : 166, portrait ? 110 : 105, ivory, portrait ? width : 1030);
    if (subtitle) {
      code(subtitle, portrait ? margin : right, portrait ? 310 : 157,
        portrait ? 39 : 32, ash, portrait ? width : 600, portrait ? 'left' : 'right');
    }
    for (let k = 0; k <= 20; k++) {
      const x = margin+width*k/20;
      for (let j = 0; j < 4; j++) {
        const y = first+step*j+bar;
        const len = k%5 ? 6 : 13;
        line(x,y-len,x,y+len+14,'#494843',1.5);
      }
    }
    rows.forEach(([name, score, extra], j) => {
      const y = first+j*step;
      const ours = name.startsWith('Linsang');
      const color = ours ? ember : ivory;
      const p = rise(start+.085*j, i ? 1.02 : cue.bench_ticks[0]-start);
      type(name, margin, y, portrait ? 52 : 47, color, portrait ? width-300 : 950);
      if (extra) code(extra, portrait ? margin : right-304, portrait ? y+52 : y-3,
        portrait ? 33 : 32, ash, 270, portrait ? 'left' : 'right');
      code((score*p).toFixed(1)+'%', right, y, portrait ? 76 : 68, color, 286, 'right');
      rect(margin,y+bar,width,16,'#302F2C');
      rect(margin,y+bar,width*score*p/100,16,ours ? ember : '#ABA89F');
    });
    const foot = portrait ? 1582 : 958;
    if (i === 2) code('Clean pass',margin,portrait ? 398 : 226,portrait ? 32 : 26);
    if (portrait || i === 2) {
      notes.forEach((s,j) => layer(i === 2 && j ? rise(cue.bench_ticks[3],.35) : 1,
        () => code(s,margin,foot+j*(portrait ? 62 : 44),portrait ? 36 : 27)));
    } else code(notes.join(' · '),margin,foot,28);
  }

  const metrics = [
    [1252,0,' MiB','Idle CPU RAM (i7-10610U, 0 GPU)'],
    [18.35,2,' tok/s','Raw CPU generation'],
    [3.21,2,'x','PrefixFreeze TTFT speedup'],
    [4.64,2,' ms','Offline MicroIndex KB (<= 450 tok)']
  ];
  function hardware() {
    rect(0,0,w,h,paper);
    const column = portrait ? width : (width-86)/2;
    metrics.forEach(([value, digits, unit, label],i) => {
      const x = margin+(portrait ? 0 : i%2*(column+86));
      const y = portrait ? 179+i*347 : 132+Math.floor(i/2)*350;
      const p = rise(cue.paper_flash_2+i*.48,1.35);
      line(x,y,x+column,y,ink);
      const number = (value*p).toFixed(digits).replace(/^(\d)(\d{3})$/, '$1,$2');
      code(number+unit,x,y+(portrait ? 166 : 151),portrait ? 135 : 110,ink,column);
      type(label,x,y+(portrait ? 246 : 231),portrait ? 47 : 38,ink,column);
    });
    const y = portrait ? 1566 : 890;
    line(margin,y,w-margin,y,ink);
    type('Built for bounded craft, not trillion-parameter trivia.',margin,y+72,portrait ? 41 : 42,ink);
    code('Audited: 0 critical · 0 high · 0 medium.',margin,y+133,portrait ? 35 : 28,ink);
  }
  // Original 32-unit Studio mark, in tail-to-head drawing order.
  const segments = [
    new Path2D('M2.5 21.5C5.5 21.5 7.2 19.8 8.8 17.5L10.6 18.9C8.6 21.8 6.2 23.8 2.5 23.8V21.5Z'),
    new Path2D('M9.6 15.8C11.4 13.4 13.4 11.8 15.6 11.0L13.2 17.4L9.8 24.0H7.1L10.8 17.2L9.6 15.8Z'),
    new Path2D('M16.9 10.6C18.6 10.2 20.3 10.1 21.9 10.3L19.2 16.7C17.6 16.6 16.1 16.8 14.6 17.2L16.9 10.6Z'),
    new Path2D('M23.2 10.5L25.0 9.0L25.8 10.6L29.5 12.2L26.8 14.4L23.6 13.9L22.0 16.9L26.4 24.0H23.4L19.8 17.6L23.2 10.5Z'),
  ];
  function lockup() {
    const start = cue.lockup_in;
    const cy = portrait ? 702 : 359;
    const scale = portrait ? 20 : 15;
    layer(1, () => {
      ctx.translate(w/2,cy);
      ctx.scale(scale,scale);
      ctx.translate(-16,-16.5);
      segments.forEach((path,i) => {
        const a = rise(start+.39*i,.79);
        layer(a*(i ? 1 : .55), () => {
          ctx.clip(path);
          const x = [2,7,14,19][i];
          rect(x,8,12*a,18,ivory);
        });
      });
      if (t >= cue.eye_ignite) {
        const pulse = 1-rise(cue.eye_ignite,.46);
        dot(25.8,11.9,1.05+.16*pulse,ember);
        layer(pulse, () => line(23.6,11.9,28,11.9,ivory,.09));
      }
    });
    const baseline = portrait ? 1095 : 677;
    layer(rise(cue.eye_ignite+.08), () => center('Linsang v1.0',baseline,portrait ? 148 : 117));
    layer(rise(cue.eye_ignite+.34), () => center('Twarga AI Labs',baseline+101,portrait ? 62 : 50));
    layer(rise(cue.eye_ignite+.62), () => {
      if (portrait) {
        code('MIT OR Apache-2.0',w/2,1397,37,ash,width,'center');
        code('github.com/Twarga/linsang',w/2,1465,37,ash,width,'center');
      } else code('MIT OR Apache-2.0 · github.com/Twarga/linsang',w/2,915,31,ash,width,'center');
    });
    layer(phase(cue.duration-.8,.8), () => rect(0,0,w,h,black));
  }

  return function setFrame(seconds, aspect) {
    portrait = aspect === '9x16';
    w = portrait ? 1080 : 1920;
    h = portrait ? 1920 : 1080;
    margin = portrait ? 72 : 132;
    width = w-2*margin;
    t = Math.max(0,Math.min(seconds,cue.duration));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    ctx.imageSmoothingQuality = 'high';
    rect(0,0,w,h,black);
    if (t < 4) opening();
    else if (t < cue.title_drop) return;
    else if (t < cue.camera_in) title();
    else if (t < cue.paper_flash_1) camera();
    else if (t < cue.prism_in) spread();
    else if (t < cue.studio_cuts[0]) prism();
    else if (t < cue.bench_in) studio(cue.studio_cuts.findLastIndex(cut => t >= cut));
    else if (t < cue.paper_flash_2) benchmark(t < cue.bench_ticks[1] ? 0 : t < cue.bench_ticks[2] ? 1 : 2);
    else if (t < cue.lockup_in) hardware();
    else lockup();
  };
}
