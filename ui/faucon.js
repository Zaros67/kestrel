'use strict';
// Faucon Blackhawk en 3D. Un seul contexte WebGL hors écran, copié dans des canvas 2D ; aucune boucle au repos.
window.Faucon=(()=>{
  // Maillage Blender en millièmes : [sommets x,y,z…, triangles a,b,c…] par pièce, l'œil en dernier
  const M=[
    [[610,767,40,73,619,81,-145,328,86,-460,404,118,-608,305,127,-238,183,87,-152,78,74,401,-27,19,1201,-423,8,946,151,8,516,467,33,1199,155,8,601,733,75,91,593,114,-133,294,119,-455,372,152,-541,314,157,-220,209,123,-135,105,110,411,2,56,1140,-359,28,922,131,28,264,615,99,1068,248,28,610,767,-40,73,619,-81,-145,328,-86,-460,404,-118,-608,305,-127,-238,183,-87,-152,78,-74,401,-27,-19,1201,-423,-8,946,151,-8,516,467,-33,1199,155,-8,601,733,-75,91,593,-114,-133,294,-119,-455,372,-152,-541,314,-157,-220,209,-123,-135,105,-110,411,2,-56,1140,-359,-28,922,131,-28,264,615,-99,1068,248,-28],[0,1,13,0,13,12,24,36,37,24,37,25,0,24,25,0,25,1,1,2,14,1,14,13,25,37,38,25,38,26,1,25,26,1,26,2,2,3,15,2,15,14,26,38,39,26,39,27,2,26,27,2,27,3,3,4,16,3,16,15,27,39,40,27,40,28,3,27,28,3,28,4,4,5,17,4,17,16,28,40,41,28,41,29,4,28,29,4,29,5,5,6,18,5,18,17,29,41,42,29,42,30,5,29,30,5,30,6,6,7,19,6,19,18,30,42,43,30,43,31,6,30,31,6,31,7,7,8,20,7,20,19,31,43,44,31,44,32,7,31,32,7,32,8,8,9,21,8,21,20,32,44,45,32,45,33,8,32,33,8,33,9,9,10,22,9,22,21,33,45,46,33,46,34,9,33,34,9,34,10,10,11,23,10,23,22,34,46,47,34,47,35,10,34,35,10,35,11,11,0,12,11,12,23,35,47,36,35,36,24,11,35,24,11,24,0,23,12,22,47,46,36,22,12,13,46,37,36,21,22,13,45,37,46,21,13,14,45,38,37,14,15,16,38,40,39,14,16,17,38,41,40,21,14,17,45,41,38,21,17,18,45,42,41,20,21,19,44,43,45,19,21,18,43,42,45]],
    [[782,1004,11,-350,943,118,-753,676,132,-804,570,126,-642,333,87,-509,507,91,532,873,23,628,962,62,-339,909,154,-726,653,167,-765,573,163,-640,391,132,-530,536,136,519,904,68,782,1004,-11,-350,943,-118,-753,676,-132,-804,570,-126,-642,333,-87,-509,507,-91,532,873,-23,628,962,-62,-339,909,-154,-726,653,-167,-765,573,-163,-640,391,-132,-530,536,-136,519,904,-68],[0,1,8,0,8,7,14,21,22,14,22,15,0,14,15,0,15,1,1,2,9,1,9,8,15,22,23,15,23,16,1,15,16,1,16,2,2,3,10,2,10,9,16,23,24,16,24,17,2,16,17,2,17,3,3,4,11,3,11,10,17,24,25,17,25,18,3,17,18,3,18,4,4,5,12,4,12,11,18,25,26,18,26,19,4,18,19,4,19,5,5,6,13,5,13,12,19,26,27,19,27,20,5,19,20,5,20,6,6,0,7,6,7,13,20,27,21,20,21,14,6,20,14,6,14,0,13,7,8,27,22,21,13,8,9,27,23,22,12,13,9,26,23,27,12,9,10,26,24,23,12,10,11,26,25,24]],
    [[-340,146,151,-671,254,109,-846,509,107,-1160,295,35,-1201,57,8,-1093,-207,8,-1050,16,25,-758,146,85,-529,176,164,-690,229,144,-854,467,141,-1133,277,78,-1170,60,50,-1103,-102,44,-1077,37,63,-764,176,127,-340,146,-151,-671,254,-109,-846,509,-107,-1160,295,-35,-1201,57,-8,-1093,-207,-8,-1050,16,-25,-758,146,-85,-529,176,-164,-690,229,-144,-854,467,-141,-1133,277,-78,-1170,60,-50,-1103,-102,-44,-1077,37,-63,-764,176,-127],[0,1,9,0,9,8,16,24,25,16,25,17,0,16,17,0,17,1,1,2,10,1,10,9,17,25,26,17,26,18,1,17,18,1,18,2,2,3,11,2,11,10,18,26,27,18,27,19,2,18,19,2,19,3,3,4,12,3,12,11,19,27,28,19,28,20,3,19,20,3,20,4,4,5,13,4,13,12,20,28,29,20,29,21,4,20,21,4,21,5,5,6,14,5,14,13,21,29,30,21,30,22,5,21,22,5,22,6,6,7,15,6,15,14,22,30,31,22,31,23,6,22,23,6,23,7,7,0,8,7,8,15,23,31,24,23,24,16,7,23,16,7,16,0,9,10,11,25,27,26,9,11,12,25,28,27,8,9,15,24,31,25,15,9,12,31,28,25,14,15,12,30,28,31,14,12,13,30,29,28]],
    [[-747,79,40,-956,-14,56,-542,-15,36,21,-307,25,75,-441,30,326,-111,8,-141,76,10,-743,61,65,-872,4,75,-537,3,58,35,-294,48,80,-405,52,297,-119,24,-145,58,35,-747,79,-40,-956,-14,-56,-542,-15,-36,21,-307,-25,75,-441,-30,326,-111,-8,-141,76,-10,-743,61,-65,-872,4,-75,-537,3,-58,35,-294,-48,80,-405,-52,297,-119,-24,-145,58,-35],[0,1,8,0,8,7,14,21,22,14,22,15,0,14,15,0,15,1,1,2,9,1,9,8,15,22,23,15,23,16,1,15,16,1,16,2,2,3,10,2,10,9,16,23,24,16,24,17,2,16,17,2,17,3,3,4,11,3,11,10,17,24,25,17,25,18,3,17,18,3,18,4,4,5,12,4,12,11,18,25,26,18,26,19,4,18,19,4,19,5,5,6,13,5,13,12,19,26,27,19,27,20,5,19,20,5,20,6,6,0,7,6,7,13,20,27,21,20,21,14,6,20,14,6,14,0,13,7,8,27,22,21,12,13,9,26,23,27,9,13,8,23,22,27,12,9,10,26,24,23,11,12,10,25,24,26]],
    [[-577,-96,70,-400,-365,39,-609,-1004,28,-196,-804,8,74,-444,8,-487,-178,93,-367,-361,72,-558,-946,62,-216,-780,36,29,-454,27,-577,-96,-70,-400,-365,-39,-609,-1004,-28,-196,-804,-8,74,-444,-8,-487,-178,-93,-367,-361,-72,-558,-946,-62,-216,-780,-36,29,-454,-27],[0,1,6,0,6,5,10,15,16,10,16,11,0,10,11,0,11,1,1,2,7,1,7,6,11,16,17,11,17,12,1,11,12,1,12,2,2,3,8,2,8,7,12,17,18,12,18,13,2,12,13,2,13,3,3,4,9,3,9,8,13,18,19,13,19,14,3,13,14,3,14,4,4,0,5,4,5,9,14,19,15,14,15,10,4,14,10,4,10,0,9,5,6,19,16,15,9,6,7,19,17,16,8,9,7,18,17,19]],
    [[802,-333,71,412,-141,40,24,-701,8,737,-332,96,421,-176,70,107,-631,18,802,-333,-71,412,-141,-40,24,-701,-8,737,-332,-96,421,-176,-70,107,-631,-18],[0,1,4,0,4,3,6,9,10,6,10,7,0,6,7,0,7,1,1,2,5,1,5,4,7,10,11,7,11,8,1,7,8,1,8,2,2,0,3,2,3,5,8,11,9,8,9,6,2,8,6,2,6,0,3,4,5,9,11,10]],
    [[-105,570,50,-340,469,50,-184,414,50,-135,542,68,-302,471,68,-191,431,68,-105,570,-50,-340,469,-50,-184,414,-50,-135,542,-68,-302,471,-68,-191,431,-68],[0,1,4,0,4,3,6,9,10,6,10,7,0,6,7,0,7,1,1,2,5,1,5,4,7,10,11,7,11,8,1,7,8,1,8,2,2,0,3,2,3,5,8,11,9,8,9,6,2,8,6,2,6,0,5,3,4,11,10,9]]
  ];
  const D=8,PI2=Math.PI*2,pose={yaw:/*YAW*/.34,pitch:/*PITCH*/.08,roll:0};
  const VS=`attribute vec3 p,n;uniform mat3 R;uniform vec3 T,V;varying vec3 q,m;
void main(){q=R*p+T;m=R*n;float w=1.-q.z/V.z;gl_Position=vec4(q.xy*V.xy,1.5*w-1.,w);}`;
  const FS=`precision highp float;varying vec3 q,m;uniform vec3 A;uniform vec4 K;
float l(vec3 n,vec3 s){return max(0.,dot(n,normalize(s-q)));}
void main(){vec3 n=normalize(m),v=normalize(vec3(0.,0.,8.)-q);
vec3 L=vec3(-2.3,3.1,5.4);
float k=l(n,L),f=l(n,vec3(3.5,-2.,3.5)),b=l(n,vec3(2.6,2.2,-3.)),e=1.-max(0.,dot(n,v)),t=length(L-q)/6.4;
float d=.015+.96*k*k/(t*t*t)+.27*f*f+.14*pow(max(0.,dot(n,normalize(normalize(L-q)+v))),24.);
vec3 c=vec3(.847,.847,.847)*d+vec3(.40,.41,.43)*b*e*e+A*A*(.9*l(n,vec3(3.6,-1.6,-2.4))*e*e);
vec3 o=A*A*(.10+.22*k)*(1.-K.x)*.35+A*A*K.x*(.86+.3*k)+vec3(.05)*K.x*k;
c=sqrt(min(mix(c,o,K.y),1.))*K.z;
gl_FragColor=K.w>.5?vec4(K.y>.5?max(c.r,max(c.g,c.b)):dot(c,vec3(.299,.587,.114)),K.y,0.,1.):vec4(c,1.);}`;
  const HV=`attribute vec2 p;uniform vec4 C;uniform vec3 V;varying vec2 u;void main(){u=p;gl_Position=vec4(C.xy+p*C.w*V.xy,0.,1.);}`;
  const HF=`precision highp float;varying vec2 u;uniform vec4 A;void main(){float r=max(0.,1.-length(u)),a=r*r*r*A.a;gl_FragColor=vec4(A.rgb*a,a);}`;
  let cv,gl,P,H,buf,quad,echec=-1e9,connu,pieces;
  const tours=new Map();

  function geometrie(){
    const out=[];pieces=[];
    M.forEach(([v,t],i)=>{
      const S=j=>[v[j*3]/1e3,v[j*3+1]/1e3,v[j*3+2]/1e3],c=[0,1,2].map(k=>{let a=1e9,b=-1e9;for(let j=k;j<v.length;j+=3){a=Math.min(a,v[j]);b=Math.max(b,v[j])}return(a+b)/2e3});
      pieces.push({i,c,o:out.length/6,n:t.length});
      for(let j=0;j<t.length;j+=3){
        const a=S(t[j]),b=S(t[j+1]),d=S(t[j+2]),x=b.map((e,k)=>e-a[k]),y=d.map((e,k)=>e-a[k]);
        const n=[x[1]*y[2]-x[2]*y[1],x[2]*y[0]-x[0]*y[2],x[0]*y[1]-x[1]*y[0]],l=Math.hypot(...n)||1;
        for(const s of[a,b,d])out.push(...s,n[0]/l,n[1]/l,n[2]/l);
      }
    });
    return new Float32Array(out);
  }
  function prog(v,f,noms){
    const p=gl.createProgram();
    for(const[t,s]of[[gl.VERTEX_SHADER,v],[gl.FRAGMENT_SHADER,f]]){const h=gl.createShader(t);gl.shaderSource(h,s);gl.compileShader(h);gl.attachShader(p,h)}
    gl.bindAttribLocation(p,0,'p');gl.linkProgram(p);
    if(!gl.getProgramParameter(p,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(p)||'shader');
    const o={p,n:gl.getAttribLocation(p,'n')};for(const u of noms)o[u]=gl.getUniformLocation(p,u);
    return o;
  }
  // Contexte à la demande ; après un échec, pas de nouvel essai avant une seconde
  let repos=0; // quatre secondes sans dessin : le contexte WebGL est rendu, il revient à la demande
  function ctx(){
    clearTimeout(repos);repos=setTimeout(()=>tours.size||free(),4000);
    if(gl&&!gl.isContextLost())return true;
    gl=null;if(performance.now()-echec<1000)return false;
    try{
      cv=document.createElement('canvas');cv.width=cv.height=16;
      const moi=cv;cv.addEventListener('webglcontextlost',e=>{e.preventDefault();if(cv===moi)gl=null});
      gl=cv.getContext('webgl',{alpha:true,antialias:true,premultipliedAlpha:true,powerPreference:'low-power'});
      if(!gl)throw 0;
      P=prog(VS,FS,['R','T','V','A','K']);H=prog(HV,HF,['C','V','A']);
      const plein=(b,d)=>{gl.bindBuffer(gl.ARRAY_BUFFER,b);gl.bufferData(gl.ARRAY_BUFFER,d,gl.STATIC_DRAW)};
      plein(buf=gl.createBuffer(),geometrie());plein(quad=gl.createBuffer(),new Float32Array([-1,-1,1,-1,-1,1,1,1]));
      gl.enable(gl.CULL_FACE);gl.blendFunc(gl.ONE,gl.ONE_MINUS_SRC_ALPHA);
      return connu=true;
    }catch(e){connu=false;gl=null;echec=performance.now();return false}
  }

  // Matrices 3x3 en lignes
  const mul=(a,b)=>{const r=[];for(let i=0;i<3;i++)for(let j=0;j<3;j++)r.push(a[i*3]*b[j]+a[i*3+1]*b[3+j]+a[i*3+2]*b[6+j]);return r};
  const app=(m,v)=>[0,3,6].map(i=>m[i]*v[0]+m[i+1]*v[1]+m[i+2]*v[2]);
  const rot=(y,p,r)=>{const[a,b,c,d,e,f]=[Math.cos(y),Math.sin(y),Math.cos(p),Math.sin(p),Math.cos(r),Math.sin(r)];
    return mul([e,-f,0,f,e,0,0,0,1],mul([1,0,0,0,c,-d,0,d,c],[a,0,b,0,1,0,-b,0,a]))};
  const borne=v=>Math.max(0,Math.min(1,v));
  let acTxt,acRVB,pinceau;
  function couleur(ac){
    if(ac===acTxt)return acRVB;
    pinceau=pinceau||document.createElement('canvas').getContext('2d');pinceau.fillStyle='#FF0000';pinceau.fillStyle=ac;
    const h=pinceau.fillStyle;acTxt=ac;
    return acRVB=h[0]==='#'?[1,3,5].map(i=>parseInt(h.substr(i,2),16)/255):[1,0,0];
  }
  const defaut=o=>({yaw:0,pitch:0,roll:0,ac:'#FF0000',eye:1,scale:1,light:1,part:0,...o});

  function rendu(w,h,o,masque){
    if(cv.width<w||cv.height<h){cv.width=Math.max(cv.width,w);cv.height=Math.max(cv.height,h)}
    const G=rot(o.yaw,o.pitch,o.roll),part=Math.max(0,o.part),eye=borne(o.eye),a=couleur(o.ac);
    // Cadre fixe, qui contient le modèle à tout yaw (pitch jusqu’à ±0.3) ; recul progressif quand les pièces s'écartent
    const s=Math.min(w/2.56,h/2.56)*2*o.scale/(1+.45*part),V=[s/w,s/h,D];
    gl.viewport(0,0,w,h);gl.clearColor(0,0,0,0);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);gl.disable(gl.BLEND);gl.useProgram(P.p);
    gl.bindBuffer(gl.ARRAY_BUFFER,buf);gl.enableVertexAttribArray(0);gl.enableVertexAttribArray(P.n);
    gl.vertexAttribPointer(0,3,gl.FLOAT,false,24,0);gl.vertexAttribPointer(P.n,3,gl.FLOAT,false,24,12);
    gl.uniform3fv(P.V,V);gl.uniform3fv(P.A,a);
    let oeil;
    for(const q of pieces){
      const c=q.c,k=part*.62,L=part?mul(G,rot((q.i%2?.7:-.7)*part,(q.i%3-1)*.45*part,0)):G;
      const pos=app(G,[c[0]*(1+k),c[1]*(1+k),c[2]+part*(q.i-3)*.3]),d=app(L,c),T=pos.map((e,i)=>e-d[i]);
      gl.uniformMatrix3fv(P.R,false,[L[0],L[3],L[6],L[1],L[4],L[7],L[2],L[5],L[8]]);gl.uniform3fv(P.T,T);
      gl.uniform4f(P.K,eye,q.i===6?1:0,borne(o.light),masque?1:0);
      gl.drawArrays(gl.TRIANGLES,q.o,q.n);
      if(q.i===6)oeil=[pos,Math.abs(L[8])];
    }
    gl.disableVertexAttribArray(P.n);
    if(!masque&&eye>0){
      const[p,face]=oeil,k=1/(1-p[2]/D);
      gl.disable(gl.DEPTH_TEST);gl.enable(gl.BLEND);gl.useProgram(H.p);
      gl.bindBuffer(gl.ARRAY_BUFFER,quad);gl.vertexAttribPointer(0,2,gl.FLOAT,false,0,0);
      gl.uniform3fv(H.V,V);gl.uniform4f(H.C,p[0]*V[0]*k,p[1]*V[1]*k,0,.36*k);
      gl.uniform4f(H.A,...a,.55*eye*borne(o.light)*face*face);
      gl.drawArrays(gl.TRIANGLE_STRIP,0,4);
    }
  }

  // Repli sans WebGL : le logo plat du document
  function plat(g,w,h,o){
    const s=Math.min(w/2.56,h/2.56)*2.4/1200*o.scale;
    g.save();g.translate(w/2,h/2);g.scale(s,s);g.translate(-672.5,-574);
    for(const[sel,f,al]of[['.lg-body','#EDEDED',1],['.lg-eye',o.ac,.2+.8*borne(o.eye)]])
      {const e=document.querySelector(sel),d=e&&e.getAttribute('d');if(!d)continue;g.globalAlpha=al*borne(o.light);g.fillStyle=f;g.fill(new Path2D(d),'evenodd')}
    g.restore();
  }

  function draw(c,opts){
    const o=defaut(opts),w=c.width,h=c.height,g=c.getContext('2d');
    if(!w||!h||!g)return;
    const f=Math.max(w,h)<=640?2:1; // suréchantillonnage des petites tailles, en plus du MSAA
    const bon=ctx();if(bon)rendu(w*f,h*f,o);
    g.save();g.setTransform(1,0,0,1,0,0);g.globalAlpha=1;g.globalCompositeOperation='source-over';g.clearRect(0,0,w,h);
    if(bon&&gl&&!gl.isContextLost()){g.imageSmoothingEnabled=true;g.drawImage(cv,0,cv.height-h*f,w*f,h*f,0,0,w,h)}
    else plat(g,w,h,o);
    g.restore();
  }

  function shade(n,opts){
    const o=defaut(opts),l=new Float32Array(n*n),e=new Uint8Array(n*n),f=4,N=n*f,px=new Uint8Array(N*N*4);
    let bon=ctx();
    if(bon){rendu(N,N,o,true);gl.readPixels(0,0,N,N,gl.RGBA,gl.UNSIGNED_BYTE,px);bon=gl&&!gl.isContextLost()}
    if(!bon){ // repli : corps d'un gris uni, œil repéré par sa couleur
      const c=document.createElement('canvas');c.width=c.height=N;const g=c.getContext('2d',{willReadFrequently:true});
      g.translate(0,N);g.scale(1,-1);plat(g,N,N,{...o,ac:'#00FF00',eye:1});
      const s=g.getImageData(0,0,N,N).data;
      for(let i=0;i<s.length;i+=4){const v=s[i+3]*borne(o.light),y=s[i+1]>s[i]+40;px[i]=y?v*borne(o.eye):v*.9;px[i+1]=y?255:0}
    }
    for(let y=0;y<n;y++)for(let x=0;x<n;x++){
      let a=0,b=0;
      for(let j=0;j<f;j++)for(let i=0;i<f;i++){const k=((N-1-y*f-j)*N+x*f+i)*4;a+=px[k];b+=px[k+1]}
      l[y*n+x]=a/(255*f*f);e[y*n+x]=b>255*f*f*.4?1:0;
    }
    return{l,e};
  }

  const lire=o=>typeof o==='function'?o():o;
  function stop(c){const t=tours.get(c);if(t){cancelAnimationFrame(t.id);tours.delete(c)}}
  function spin(c,opts,ms=900){
    stop(c);
    const t={opts},t0=performance.now();tours.set(c,t);
    const pas=now=>{
      const x=ms>0?borne((now-t0)/ms):1,o=lire(opts)||{};
      if(x<1){t.id=requestAnimationFrame(pas);draw(c,{...o,yaw:(o.yaw||0)+PI2*(x*x*x*(x*(6*x-15)+10))})}
      else{tours.delete(c);draw(c,o)}
    };
    t.id=requestAnimationFrame(pas);
  }
  function free(){
    for(const[c,t]of[...tours]){stop(c);draw(c,lire(t.opts))}
    if(gl){const x=gl.getExtension('WEBGL_lose_context');gl=null;x&&x.loseContext()}
    cv=null;
  }
  return{get ok(){return connu??ctx()},pose,draw,shade,spin,free};
})();
