// Bind the native controls to Lumen's bed, switch, select and slider styles.
// The solver and automation still use the original inputs and their events.
if(typeof document!=="undefined") {
  for(const button of document.querySelectorAll("button")){
    if(button.hasAttribute("aria-pressed")){
      button.className="lm-btn";
      const update=()=>button.classList.toggle("lm-btn--accent",button.getAttribute("aria-pressed")==="true");
      update();
      new MutationObserver(update).observe(button,{attributes:true,attributeFilter:["aria-pressed"]});
    }else if(button.id==="turn"||button.id==="mend"){
      button.className="lm-btn lm-btn--sm";
    }else{
      button.className="lm-chip";
    }
  }
  for(const input of document.querySelectorAll("input[type=checkbox]")){
    const track=document.createElement("span");
    track.className="lm-switch";
    input.setAttribute("role","switch");
    input.before(track);
    track.append(input);
    const update=()=>track.toggleAttribute("data-selected",input.checked);
    input.addEventListener("change",update);
    update();
  }
  for(const input of document.querySelectorAll("input[type=range]")){
    const label=input.labels[0];
    const slider=document.createElement("div");
    slider.className="lm-slider";
    label.className="lm-slider__head lm-slider__label";
    label.querySelector("output").className="lm-slider__value";
    const track=document.createElement("div");
    track.className="lm-slider__track";
    track.innerHTML='<span class="lm-slider__fill"></span><span class="lm-slider__thumb"></span>';
    label.before(slider);
    slider.append(label,track);
    track.append(input);
    function update(){
      const fraction=(input.valueAsNumber-Number(input.min))/(Number(input.max)-Number(input.min));
      track.style.setProperty("--progress",(fraction*100)+"%");
    }
    input.addEventListener("input",update);
    update();
  }
  const fabric=document.querySelector("#fabric");
  if(fabric){
    const select=document.createElement("div");
    select.className="lm-select";
    fabric.before(select);
    select.append(fabric);
    select.insertAdjacentHTML("beforeend",'<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 6l5 5 5-5" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>');
  }
}
