const $=id=>document.getElementById(id);
function controls(sample,home,reset,view){
  const hint=$("tip").textContent;
  $("edge").onclick=()=>sample(true);$("patch").onclick=()=>sample(false);
  $("reset").onclick=home;
  $("force").oninput=e=>$("forceValue").textContent=e.target.value+" N";
  $("friction").oninput=e=>$("gripValue").textContent=(+e.target.value).toFixed(1)+"×";
  $("friction").onchange=$("fine").onchange=reset;
  for(const id of ["heat","yarn"])$(id).onclick=()=>{
    const heat=id==="heat";
    $("heat").setAttribute("aria-pressed",heat);$("yarn").setAttribute("aria-pressed",!heat);
    $("tip").textContent=heat?"Area change · teal at rest, amber to red under stretch":hint;
    view(heat);
  };
}

const PASS_SUPPORT=-1,PASS_FABRIC=0,PASS_STRETCH=1,PASS_LAYERS=2,PASS_DEPTH=3,PASS_SHADOW=4,PASS_YARN_ENDS=5;

// WebGL consumes material coordinates and current vertices. It never advances the solver.
function renderer(canvas,n,rows,pair=false) {
  const gl=canvas.getContext("webgl2",{antialias:true,alpha:true});
  if(!gl) throw Error("Knit Studio needs WebGL 2. Enable graphics acceleration or try another browser.");
  const packed=pair&&typeof bundle!=="undefined"&&bundle?.packed;
  const MAX_SECTORS=48; // FOLDS.round is the largest lab grid.
  const INDENT_RADIUS_M=.045; // Match the footprint in cuff.rs.
  const program=gl.createProgram();
  function shader(kind,src) {
    const s=gl.createShader(kind);gl.shaderSource(s,"#version 300 es\nprecision highp float;\n"+src);
    gl.compileShader(s);
    if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(s));
    gl.attachShader(program,s);
  }
  shader(gl.VERTEX_SHADER,`
    layout(location=0) in vec3 position;
    layout(location=1) in vec3 normal;
    layout(location=2) in vec3 material;
    uniform vec2 scale;
    uniform vec3 view; // orbit, pan x and pan z
    uniform bool pair;
    uniform highp int mode;
    uniform vec2 shadowFit;
    uniform vec2 band[${MAX_SECTORS}]; // limb distance and compression in metres
    uniform int sizeSkin;
    out vec3 norm,uv,world,shadow;
    out float height;
    void main(){
      float c=cos(view.x),s=sin(view.x);
      mat2 orbit=mat2(c,s,-s,c);
      vec3 pos=position,n=normal;
      if(mode<${PASS_FABRIC}&&sizeSkin>0){
        float x=fract(material.x)*float(sizeSkin);
        int i=int(x)%sizeSkin;
        vec2 dent=mix(band[i],band[(i+1)%sizeSkin],fract(x));
        // The CPU contact surface uses the same compact footprint (Indent::at).
        float z=clamp((material.y-dent.x)/${INDENT_RADIUS_M},-1.,1.);
        float q=z*z,w=1.-q;
        pos-=n*(dent.y*(1.-5.*q)*w*w*w);
        n.z+=dent.y*2.*z*(8.-20.*q)*w*w/${INDENT_RADIUS_M};
      }
      vec2 p=orbit*pos.xy;
      gl_Position=vec4((vec2(p.x,pos.z)+view.yz)*scale,-p.y*3.,1.);
      // The shadow slope is the key light's Z/Y ratio (.44/.72).
      // Both projections use metres so zoom preserves the separation threshold.
      shadow=vec3(vec2(p.x+p.y,pos.z-shadowFit.x-.611111*p.y)*shadowFit.y,-p.y*3.);
      if(mode==${PASS_SHADOW})gl_Position=vec4(shadow,1.);
      world=vec3(p,pos.z); norm=vec3(orbit*n.xy,n.z); uv=material; height=length(position.xy)-.05;
    }`);
  shader(gl.FRAGMENT_SHADER,`
    in vec3 norm,uv,world,shadow;
    uniform sampler2D shadowMap;
    uniform bool shadowEnabled;
    uniform bool mapped;
    uniform bool torn;
    uniform sampler2D damageMap;
    uniform sampler2D threadMap,coverageMap,reliefMap;
    in float height;
    uniform highp int mode;
    uniform bool pair;
    out vec4 pixel;
    float rib(float x){
      return cos(6.283185*x)*clamp(1.-fwidth(x),0.,1.);
    }
    float occlusion(){
      if(!shadowEnabled)return 0.;
      vec3 q=shadow*.5+.5;
      vec2 texel=1./vec2(textureSize(shadowMap,0));
      float shade=0.;
      for(int x=-1;x<=1;x++)for(int y=-1;y<=1;y++){
        float depth=texture(shadowMap,q.xy+vec2(x,y)*texel).r;
        shade+=smoothstep(.002,.006,q.z-depth);
      }
      return shade/9.;
    }
    // Red encodes signed distance across an 8 mm rim. At grazing angles or
    // far away, blend thread rows to their mean coverage to avoid shimmer.
    vec2 surviving(){
      vec4 field=texture(damageMap,uv.xy);
      float dist=(.5-field.r)*8.;
      float pixelWidth=max(.05,fwidth(dist));
      float cloth=clamp(.5+dist/pixelWidth,0.,1.);
      float edge=cloth-clamp(.5+(dist-.55)/pixelWidth,0.,1.);
      float left=1.-field.b;
      float rate=1./max(fwidth(field.g),.001);
      float row=min(left*rate,clamp(.5+(.5*left-abs(field.g-.5))*rate,0.,1.));
      float rows=mix(row,left,smoothstep(.30,.86,fwidth(field.g)));
      float body=mix(left,rows,.88*smoothstep(.30,.58,field.b));
      float caught=rows*smoothstep(.8,.84,field.b);
      return vec2(clamp(mix(caught,body,cloth)+.4*edge,0.,1.),edge);
    }
    void main(){
      if(mode==${PASS_YARN_ENDS}){pixel=vec4(.085,.062,.07,uv.x);return;}
      vec2 yarnLeft=torn?surviving():vec2(1.,0.);
      if(mode==${PASS_SHADOW}){
        if(texture(coverageMap,uv.xy).${packed?"b":"a"}*yarnLeft.x<.45)discard;
        pixel=vec4(0.);return;
      }
      vec3 n=normalize(norm);
      if(n.y<0.)n=-n;
      vec3 light=normalize(vec3(-.72,.72,.44));
      float side=max(0.,dot(n,light));
      float sheen=pow(max(0.,dot(normalize(light+vec3(0,1,0)),n)),19.);
      float rim=pow(1.-abs(n.y),3.);
      vec3 base=(pair?vec3(.89,.715,.625):vec3(.69,.66,.61))*(.77+.27*side)+.04*sheen;
      if(mode<${PASS_FABRIC}){pixel=vec4(base*(1.-.22*occlusion()),1.);return;}
      if(torn && yarnLeft.x<.003)discard;
      if(mapped && mode!=${PASS_STRETCH}){
        float opacity=texture(coverageMap,uv.xy).${packed?"b":"a"}*yarnLeft.x;
        opacity=mix(opacity,1.,.52*yarnLeft.y*yarnLeft.x);
        if(opacity<.003)discard;
        if(mode==${PASS_DEPTH}){pixel=vec4(0.);return;}
        float opticalPath=1./(max(.22,abs(n.y))*clamp(uv.z,.5,4.));
        vec4 yarn=texture(threadMap,uv.xy);
        vec3 thread=yarn.rgb*(1.-.33*yarnLeft.y);
        if(mode==${PASS_LAYERS}){
          // All layers contribute transmission. Divide optical depth between
          // this pass and the surface pass to preserve a single sheet's opacity.
          float a=1.-pow(max(1.-opacity,0.),.65*opticalPath);
          pixel=vec4(thread*.65,a);
          return;
        }
        // Derive a tangent frame from the deformed triangle. Shared solver
        // points may have distinct material coordinates either side of a seam.
        vec3 dx=dFdx(world),dy=dFdy(world);
        vec2 tx=dFdx(uv.xy),ty=dFdy(uv.xy);
        float det=tx.x*ty.y-tx.y*ty.x;
        vec3 tangent=(dx*ty.y-dy*tx.y)*sign(det);
        vec3 bitangent=(dy*tx.x-dx*ty.x)*sign(det);
        vec4 relief=${packed?"vec4(texture(coverageMap,uv.xy).rg,0.,yarn.a)":"texture(reliefMap,uv.xy)"};
        vec2 bump=relief.rg*2.-1.;
        vec3 m=n;
        if(dot(tangent,tangent)>1e-20 && dot(bitangent,bitangent)>1e-20){
          m=normalize(n+normalize(tangent)*bump.x+normalize(bitangent)*bump.y);
        }
        float a=1.-pow(max(1.-opacity,0.),.35*opticalPath);
        float coverage=1.-pow(max(1.-opacity,0.),opticalPath);
        float diffuse=.53+.74*max(0.,dot(m,light));
        float lobe=pow(max(0.,dot(m,normalize(vec3(-.43,1.,.12)))),19.);
        float silk=pow(max(0.,dot(m,normalize(vec3(.74,1.,.04)))),31.);
        vec3 highlight=vec3(.18,.16,.17)*(lobe+.46*silk)*(.5+relief.a);
        vec3 lit=thread*diffuse+highlight+vec3(.074,.067,.083)*rim;
        lit*=1.-.58*occlusion();
        vec3 surface=thread*.65+(lit-thread*.65)*(coverage/max(.001,a));
        pixel=vec4(surface,a);
        return;
      }
      // Use rest coordinates for the stitch pattern so it travels with the cloth.
      float stitch=.53*rib(uv.x*116.)+.32*rib(uv.y*138.+.16*sin(uv.x*364.425));
      float fine=.22*rib(uv.x*232.+uv.y*126.);
      float cuff=1.-smoothstep(.068,.072,uv.y);
      float stripe=1.-smoothstep(.004,.006,abs(uv.y-.041));
      float extension=clamp(uv.z-1.,0.,1.);
      if(pair){
        stitch=.56*rib(uv.x*128.)+.45*rib(uv.y*315.);
        cuff=1.-smoothstep(.043,.047,uv.y);
        stripe=0.;
      }
      vec3 dye=mix(vec3(.132,.149,.174),vec3(.054,.075,.085),cuff);
      dye=mix(dye,vec3(.21,.60,.48),stripe);
      vec3 yarn=dye*(.58+side*.88)+vec3(.093,.1,.11)*sheen+vec3(.105,.142,.135)*rim;
      if(pair){
        float gloss=pow(max(0.,dot(n,normalize(vec3(-.41,.94,.13)))),10.);
        yarn=vec3(.084,.073,.103)*(.45+.8*side)+vec3(.14,.125,.134)*gloss+vec3(.19,.16,.15)*rim;
        yarn*=1.-.4*cuff;
      }
      yarn+=vec3(.043)*(stitch+fine);
      float transmission=(1.-cuff)*(.15+.45*extension)*(1.-.44*rim);
      if(pair) transmission=(.08+.31*(1.-cuff)+.48*extension)*(1.-.85*rim);
      vec3 color=mix(yarn,base,transmission);
      if(!pair)color*=.85+.15*smoothstep(-.0006,.002,height);
      if(mode==${PASS_STRETCH}){
        float t=clamp((uv.z-1.)*2.6,0.,1.);
        color=mix(vec3(.06,.32,.34),vec3(.97,.82,.39),smoothstep(0.,.65,t));
        color=mix(color,vec3(.95,.24,.14),smoothstep(.62,1.,t))*(.78+.22*side);
      }
      pixel=pair&&mode==${PASS_FABRIC}?vec4(yarn,1.-transmission):vec4(color,1.);
    }`);
  gl.linkProgram(program);
  if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);gl.enable(gl.DEPTH_TEST);
  const mode=gl.getUniformLocation(program,"mode"),scale=gl.getUniformLocation(program,"scale");
  gl.uniform1i(gl.getUniformLocation(program,"pair"),+pair);
  const orbit=gl.getUniformLocation(program,"view");
  gl.uniform3f(orbit,0,0,.12);
  const sizeSkin=gl.getUniformLocation(program,"sizeSkin"),band=gl.getUniformLocation(program,"band[0]");
  function compress(profile){
    gl.uniform1i(sizeSkin,profile?profile.length/2:0);
    if(profile)gl.uniform2fv(band,profile);
  }
  if(pair) return fittedRenderer(gl,canvas,scale,mode,orbit,program,compress);
  const data=new Float32Array((n+1)*rows*9),ix=[];
  for(let j=0;j<rows-1;j++)for(let i=0;i<n;i++){
    const a=j*(n+1)+i,b=a+n+1;
    ix.push(a,b,a+1,a+1,b,b+1);
  }
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,new Uint16Array(ix),gl.STATIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER,data.byteLength,gl.DYNAMIC_DRAW);
  for(let i=0;i<3;i++){gl.enableVertexAttribArray(i);gl.vertexAttribPointer(i,3,gl.FLOAT,false,36,i*12);}
  const index=(j,i)=>3*(Math.min(rows-1,Math.max(0,j))*n+(i+n)%n);
  function draw(p,view) {
    for(let j=0,k=0;j<rows;j++)for(let i=0;i<=n;i++,k+=9){
      const theta=i*2*Math.PI/n;
      if(!p){
        const x=Math.cos(theta),y=Math.sin(theta);
        data[k]=x*.049;data[k+1]=y*.049;data[k+2]=.013-.266*j/(rows-1);
        data[k+3]=x;data[k+4]=y;data[k+5]=0;
        data[k+6]=-i/n;data[k+7]=-data[k+2];
        continue;
      }
      const a=index(j,i),l=index(j,i-1),r=index(j,i+1),t=index(j-1,i),b=index(j+1,i);
      const x=p[r]-p[l],y=p[r+1]-p[l+1],z=p[r+2]-p[l+2];
      const u=p[t]-p[b],v=p[t+1]-p[b+1],w=p[t+2]-p[b+2];
      const nx=y*w-z*v,ny=z*u-x*w,nz=x*v-y*u;
      const mag=Math.sqrt(nx*nx+ny*ny+nz*nz)||1;
      data[k]=p[a];data[k+1]=p[a+1];data[k+2]=p[a+2];
      data[k+3]=nx/mag;data[k+4]=ny/mag;data[k+5]=nz/mag;
      data[k+6]=i/n;data[k+7]=j/(rows-1);
      data[k+8]=mag/(.1*Math.sin(2*Math.PI/n)*.24/(rows-1)*(j===0||j===rows-1?1:2));
    }
    gl.uniform1i(mode,view);gl.bufferSubData(gl.ARRAY_BUFFER,0,data);
    gl.drawElements(gl.TRIANGLES,ix.length,gl.UNSIGNED_SHORT,0);
  }
  return (points,heat,px,profile)=>{
    compress(profile);
    gl.viewport(0,0,canvas.width,canvas.height);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    gl.uniform2f(scale,2*px/canvas.clientWidth,2*px/canvas.clientHeight);
    draw(null,PASS_SUPPORT);draw(points,heat?PASS_STRETCH:PASS_FABRIC);
  };
}
