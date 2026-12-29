// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/085kcdzz77wct.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/085kcdzz77wct.js:1: SyntaxError (1:124): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,901414,t=>{"use strict";var e=t.i(191788),o=t.i(996847);let n=Object.entries(t.i(195214).breakpoints),r=!1,i=new Map,s=!1;t.s(["useBreakpoints",0,function(t){let[a,l]=(0,e.useState)("not-set");i.set(t,l);let c=t=>n.reduce((e,[o,[n,r]])=>n<=t&&t<=r?o:e,"group5"),u=(0,o.default)(()=>{i.forEach(t=>{t(c(window.innerWidth))})},300);return(0,e.useEffect)(()=>(s=!0,l(c(window.innerWidth)),r||(r=!0,window.addEventListener("resize",u)),()=>{}),[]),[a,s]}],901414)},167971,253772,t=>{"use strict";var e=t.i(391398),o=t.i(191788),n=t.i(730943),r=t.i(901414),i=t.i(468364),s=t.i(65739),a=t.i(760814),l=t.i(339228);let c=a.css`
  clip-path: polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%);
  width: 16px;
  height: 12px;
`,u=(t,e,o)=>o?t.container.onDefaultBG4.value:e?t.container.onInverseBG3.value:t.container.onDefaultBG3.value,d=a.default.div.withConfig({displayName:"Popover.styles__PopoverOverlayBgStyled",componentId:"sc-a280de2f-0"})`
  display: none;

  ${(0,l.applyStylesForBreakpoints)(a.css`
      display: block;
      position: fixed;
      top: 0;
      left: 0;
      z-index: 0;
      opacity: 0.2;
      width: 100%;
      height: 100%;
      background-color: #000000;
    `,"group1","group2")};
`,p=a.default.div.withConfig({displayName:"Popover.styles__PopoverWrapperStyled",componentId:"sc-a280de2f-1"})`
  position: relative;
  display: flex;
  align-items: center;
`,h=a.default.div.withConfig({displayName:"Popover.styles__PopoverStyled",componentId:"sc-a280de2f-2"})`
  ${({theme:t,$isOpen:e,$animate:o,$alignment:n,$widthDiff:r,$withTransition:i,$isInverse:s,$isLight:d,$isOnLeftEdge:p})=>a.css`
    position: absolute;
    min-width: 140px;
    background-color: ${u(t,s,d)};
    width: fit-content;
    display: ${e?"grid":"none"};
    justify-items: start;
    padding: 16px;
    top: 50%;
    opacity: ${+!!o};
    z-index: 10000;

    ${i&&a.css`
      transition: opacity 0.2s linear;
    `}

    &::before {
      display: block;
      content: '';
      background-color: ${u(t,s,d)};
      ${c};
      position: absolute;
    }

    /* !important is needed to beat parent layouts that force a colour on all descendants, e.g. the listicle layout */
    ${d&&a.css`
      button {
        color: ${t.interactive5.onDefaultBG.default.value} !important;

        &:hover,
        &:focus,
        &:active {
          color: ${t.interactive5.onDefaultBG.default.value} !important;
        }

        &:focus {
          outline-color: ${t.interactive5.onDefaultBG.pressed.value};
        }

        &:disabled {
          color: ${t.interactive5.onDefaultBG.disabled.value} !important;
        }

        * {
          color: inherit !important;
        }
      }
    `}

    /* top and bottom */

    ${"top"===n&&a.css`
      top: unset;
      bottom: calc(100% + 12px);
      left: ${`-${r}px`};

      &::before {
        top: unset;
        bottom: 0;
        left: calc(50% - 8px);
        transform: translateY(50%);
      }
    `}

    ${"bottom"===n&&a.css`
      left: ${`-${r}px`};
      top: calc(100% + 8px);
      bottom: unset;

      ${(0,l.applyStylesForBreakpoints)(a.css`
          max-height: calc(100vh - 32px);
          overflow-y: auto;
        `,"group2")}

      ${p&&a.css`
        @media screen and (max-width: 1366px) and (min-width: 1008px) {
          left: ${`calc(-${r}px + 60px)`};
        }
      `}

      &::before {
        transform: translateY(-50%);
        left: calc(50% - 8px);
        bottom: unset;
        top: 0;

        @media screen and (max-width: 1366px) and (min-width: 1008px) {
          left: calc(12% - 8px);
        }
      }
    `}

    /* top / bottom + right / left */

    ${"top-right"===n&&a.css`
      top: unset;
      right: 0;
      bottom: calc(100% + 12px);

      &::before {
        top: unset;
        bottom: 0;
        right: 8px;
        transform: translateY(50%);
      }
    `}

    ${"top-left"===n&&a.css`
      top: unset;
      bottom: calc(100% + 12px);

      &::before {
        top: unset;
        bottom: 0;
        left: 8px;
        transform: translateY(50%);
      }
    `}


    ${"bottom-right"===n&&a.css`
      bottom: unset;
      top: calc(100% + 8px);
      left: unset;
      right: 0;

      &::before {
        bottom: unset;
        top: 0;
        right: 8px;
        transform: translateY(-50%);
      }
    `}

    ${"bottom-left"===n&&a.css`
      bottom: unset;
      top: calc(100% + 8px);

      &::before {
        bottom: unset;
        top: 0;
        left: 8px;
        transform: translateY(-50%);
      }
    `} /* left and right */


    ${"left"===n&&a.css`
      transform: translateX(-100%) translateY(-50%);

      &::before {
        ${c};
        top: calc(50% - 8px);
        right: 0;
        transform: translateX(50%);
      }
    `}

    ${"right"===n&&a.css`
      left: unset;
      transform: translateX(100%) translateY(-50%);
      right: 0;

      &::before {
        ${c};
        top: calc(50% - 8px);
        left: 0;
        transform: translateX(-50%);
      }
    `} /* left / right + top / bottom */

    ${"left-top"===n&&a.css`
      bottom: unset;
      top: 0;
      transform: translateX(-100%);

      &::before {
        ${c};
        bottom: unset;
        right: 0;
        top: 8px;
        transform: translateX(50%);
      }
    `}


    ${"left-bottom"===n&&a.css`
      bottom: 0;
      top: unset;
      transform: translateX(-100%);

      &::before {
        ${c};
        bottom: 8px;
        right: 0;
        top: unset;
        transform: translateX(50%);
      }
    `}

    ${"right-top"===n&&a.css`
      bottom: unset;
      top: 0;
      right: 0;
      transform: translateX(100%);

      &::before {
        ${c};
        bottom: unset;
        left: 0;
        top: 8px;
        transform: translateX(-50%);
      }
    `}


    ${"right-bottom"===n&&a.css`
      bottom: 0;
      top: unset;
      transform: translateX(100%);
      right: 0;

      &::before {
        ${c};
        bottom: 8px;
        left: 0;
        top: unset;
        transform: translateX(-50%);
      }
    `}
  `}

  ${(0,l.applyStylesForBreakpoints)(a.css`
      margin-left: -16px;
      margin-right: -16px;
      width: calc(100vw - 32px);
      padding: 24px 16px;
      position: fixed;
      top: unset;
      bottom: 0;
      left: 16px;
      right: unset;
      display: grid;

      /* TODO
      this should come from the content property => the content should
      determine the gap between its components, not the Popover
      */
      gap: 16px;

      &::before {
        display: none;
      }
    `,"group1","group2")};
`,f=a.default.button.withConfig({displayName:"Popover.styles__CloseButton",componentId:"sc-a280de2f-3"})`
  display: none;
  ${(0,l.applyStylesForBreakpoints)(a.css`
      ${({theme:t,$isLight:e})=>a.css`
        display: block;
        position: absolute;
        transform: translateX(calc(-100%));
        right: 0;
        top: 24px;
        cursor: pointer;
        color: ${e?t.interactive5.onDefaultBG.default.value:t.interactive5.onInverseBG.default.value};
      `};
    `,"group1","group2")};
`;t.s(["CloseButton",0,f,"PopoverOverlayBgStyled",0,d,"PopoverStyled",0,h,"PopoverWrapperStyled",0,p],253772);let v=(0,o.memo)((0,o.forwardRef)(({content:t,trigger:o,isOpen:n,isInverse:r,isLight:i,isOnLeftEdge:a,withOverlayBackground:l,withTransition:c,animate:u,transition:p,alignment:v,widthDiff:m,togglePopover:g},b)=>(0,e.jsxs)(e.Fragment,{children:[l&&(0,e.jsx)(d,{"data-testid":"popoverOverlay"}),(0,e.jsx)(h,{ref:b,$isOnLeftEdge:a,$isInverse:r,$isLight:i,"data-testid":"popoverStyled",className:"popover",$isOpen:n,$withTransition:c,$animate:u,$transition:p,$alignment:v,$widthDiff:m??0,tabIndex:-1,children:(0,e.jsxs)(e.Fragment,{children:[t,"hover"!==o&&(0,e.jsx)(f,{"data-testid":"popoverCloseButton",$isLight:i,onClick:()=>g(!1),children:(0,e.jsx)(s.default,{name:"actions:close",width:20,height:20})})]})})]})));t.s(["default",0,({content:t,trigger:s="click",alignment:a="bottom",withTransition:l,transition:c,children:u,isInverse:d=!1,isLight:h=!1,isOnLeftEdge:f,withOverlayBackground:m=!1,onOpenChange:g})=>{let[b,y]=(0,o.useState)(!1),[w,_]=(0,o.useState)(null),[x,k]=(0,o.useState)(null),[E,$]=(0,o.useState)(!1),[O]=(0,r.useBreakpoints)("popover"),C=["group1","group2"].includes(O),S=(0,o.useRef)(null),B=(0,o.useRef)(null),P=(0,o.useRef)(null),I=(0,o.useCallback)(t=>{if(B.current=t,t){let{height:e,width:o}=t.getBoundingClientRect();k({height:e,width:o}),"click"===s&&requestAnimationFrame(()=>{t&&(t.focus(),"function"==typeof t.scrollIntoView&&t.scrollIntoView({behavior:"smooth",block:"nearest"}))})}},[s]),R=(0,o.useCallback)(t=>{if(P.current=t,t){let{height:e,width:o}=t.getBoundingClientRect();_({height:e,width:o})}},[]);(0,i.useResizeObserver)(B,t=>{let[{contentRect:e}]=t,{height:o,width:n}=e;(x?.height!==o||x?.width!==n)&&k({height:o,width:n})},100),(0,i.useResizeObserver)(P,t=>{let[{contentRect:e}]=t,{height:o,width:n}=e;(w?.height!==o||w?.width!==n)&&_({height:o,width:n})},100);let j=(0,o.useCallback)(t=>{let e=t?y:$,o=t?$:y,n=t?10:200;e(t),setTimeout(()=>{o(t)},n),g?.(t)},[g]),T=(0,o.useCallback)(()=>"hover"===s&&j(!b),[b,j,s]),A=(0,o.useCallback)(()=>"focus"===s&&j(!b),[b,j,s]),L=(0,o.useCallback)(()=>"click"===s?null:"hover"===s&&j(!1),[j,s]),M=(0,o.useCallback)(()=>"click"!==s&&j(!1),[j,s]),D=(0,o.useCallback)(t=>{S.current&&!S.current?.contains(t.target)&&j(!1)},[j]);(0,o.useEffect)(()=>(document.addEventListener("click",t=>D(t)),document.addEventListener("keydown",t=>{let{key:e,keyCode:o}=t;("Escape"===e||"Esc"===e||27===o)&&(j(!1),document.activeElement.blur())}),()=>document.removeEventListener("click",D)),[M,j,b,D]);let F=x&&w&&Math.abs(x?.width-w?.width)/2;return u?(0,e.jsxs)(p,{"data-testid":"popoverWrapper",ref:S,id:"popover-wrapper",onClick:t=>{let e=t.target;"click"===s&&e?.closest("#popover-trigger")&&j(!b)},onMouseEnter:T,onMouseLeave:L,onBlur:M,onFocus:A,children:[(0,e.jsx)("div",{"data-testid":"popoverTrigger",id:"popover-trigger",ref:R,children:u}),b&&(C?(0,n.createPortal)((0,e.jsx)(v,{ref:I,content:t,trigger:s,isOpen:b,isInverse:d,isLight:h,isOnLeftEdge:f,withOverlayBackground:m,withTransition:l,animate:E,transition:c,alignment:a,widthDiff:F,togglePopover:j}),document.body):(0,e.jsx)(v,{ref:I,content:t,trigger:s,isOpen:b,isInverse:d,isLight:h,isOnLeftEdge:f,withOverlayBackground:m,withTransition:l,animate:E,transition:c,alignment:a,widthDiff:F,togglePopover:j}))]}):null}],167971)},490602,t=>{"use strict";var e=t.i(391398),o=t.i(84541),n=t.i(868783),r=t.i(746857),i=t.i(704570),s=t.i(167971),a=t.i(191788);let l={facebook:{text:"Facebook",icon:"social:facebook",onClick:t=>{let e=`https://www.facebook.com/sharer/sharer.php?u=${encodeURIComponent(t)}`;window.open(e,"_blank")}},twitter:{text:"X (Twitter)",icon:"social:x",onClick:t=>{let e=`https://twitter.com/intent/tweet?url=${encodeURIComponent(t)}`;window.open(e,"_blank")}},linkedin:{text:"LinkedIn",icon:"social:linkedin",onClick:t=>{let e=encodeURIComponent(t),o=`https://www.linkedin.com/shareArticle?mini=true&url=${e}`;window.open(o,"_blank")}},email:{text:"Email",icon:"social:email",onClick:(t,e)=>{let o=`Shared from BBC: ${e||t}`,n=`Check this out from the BBC: ${t}`,r=`mailto:?subject=${encodeURIComponent(o)}&body=${encodeURIComponent(n)}`;window.location.href=r}},copy:{text:"Copy",icon:"social:copy",onClick:async t=>{await navigator.clipboard.writeText(t)}}},c=({type:t,withoutPadding:n=!1,link:r,isInverse:i=!0,title:s,isAv:c,contentId:u,avProperties:d,contentTopic:p})=>{let h=l[t],[f,v]=(0,a.useState)(!1),{onClick:m,text:g,icon:b}=h;return(0,e.jsx)(o.default,{withoutPaddingInline:n,testId:`${t}ShareButton`,type:"social-unboxed-share",isInverse:i,icon:f?"actions:checkmark":b,onClick:()=>{"copy"===t&&v(!0),window.analytics.sendEvent({eventGrouping:c?"av_share":"article_share",eventProperties:{item_link:r,contentId:u,...d||{},...p?{content_topic:p}:{},item_name:t}}),m(r,s)},text:f?"Link copied":g,disabled:f,isInPopover:!0})},u=(t,o,n,r,i,s,a)=>Object.keys(l).map((l,u)=>(0,e.jsx)(c,{isAv:r,type:l,...i&&{contentId:i},contentTopic:s,link:`https://bbc.com${t}`,isInverse:o,group_name:"share_menu",title:n,avProperties:a},u)),d=(0,n.withCMSFallback)(({trigger:t,isInverse:n=!1,isButtonInverse:a=!1,isPopoverLight:l=!1,iconPosition:c="left",withoutPaddingInline:d=!1,href:p,title:h,isOnLeftEdge:f,type:v="unboxed-share",size:m="small",alignment:g,withOverlayBackground:b=!1,avProperties:y,iconOnly:w=!1,isAvContent:_,onOpenChange:x})=>{let{asPath:k}=(0,r.useAppRouter)(),{type:E,id:$=""}=(0,i.usePageData)(),O=u(p||k,n,h,_??("audio"===E||"video"===E||"/video"===k),$,"",y);return(0,e.jsx)(s.default,{withOverlayBackground:b,alignment:g,isInverse:n,isLight:l,trigger:t,content:O,isOnLeftEdge:f,onOpenChange:x,children:(0,e.jsx)(o.default,{isInverse:a,withoutPaddingInline:d,size:m,iconPosition:c,testId:"socialShareTriggerButton",type:v,icon:"social:share",ariaLabel:w?"Share":void 0,...!w&&{text:"Share"}})})},({isInverse:t=!1,iconPosition:n="left",withoutPaddingInline:r=!1,trigger:i,isOnLeftEdge:a,href:u=window.location.pathname})=>(0,e.jsx)(s.default,{isInverse:t,trigger:i,content:Object.keys(l).map((o,n)=>(0,e.jsx)(c,{type:o,link:u,isInverse:t,isAv:!1,contentTopic:""},n)),isOnLeftEdge:a,children:(0,e.jsx)(o.default,{isInverse:t,withoutPaddingInline:r,size:"small",iconPosition:n,testId:"socialShareTriggerButton",type:"unboxed-share",icon:"social:share",text:"Share"})}));t.s(["default",0,d,"getSocialPopoverContent",0,u],490602)},606919,t=>{"use strict";var e=t.i(508259);t.s(["getAuthUrl",0,(t,o)=>{let n,r;try{r=(n=new URL(t)).searchParams}catch(o){e.logger.error(`Failed to construct authURL. Using: ${t} instead. Error: ${o}`),r=new URLSearchParams}for(let t in o)r.append(t,o[t]);return n?n.toString():`${t}?${r.toString()}`}],606919)},318438,t=>{"use strict";t.s(["siteLabel",0,{production:"BBCS_BBC",test:"BBCS_BBC_TEST"}])},251870,t=>{"use strict";var e=function(){if("u">typeof Map)return Map;function t(t,e){var o=-1;return t.some(function(t,n){return t[0]===e&&(o=n,!0)}),o}function e(){this.__entries__=[]}return Object.defineProperty(e.prototype,"size",{get:function(){return this.__entries__.length},enumerable:!0,configurable:!0}),e.prototype.get=function(e){var o=t(this.__entries__,e),n=this.__entries__[o];return n&&n[1]},e.prototype.set=function(e,o){var n=t(this.__entries__,e);~n?this.__entries__[n][1]=o:this.__entries__.push([e,o])},e.prototype.delete=function(e){var o=this.__entries__,n=t(o,e);~n&&o.splice(n,1)},e.prototype.has=function(e){return!!~t(this.__entries__,e)},e.prototype.clear=function(){this.__entries__.splice(0)},e.prototype.forEach=function(t,e){void 0===e&&(e=null);for(var o=0,n=this.__entries__;o<n.length;o++){var r=n[o];t.call(e,r[1],r[0])}},e}(),o="u">typeof window&&"u">typeof document&&window.document===document,n=t.g.Math===Math?t.g:"u">typeof self&&self.Math===Math?self:"u">typeof window&&window.Math===Math?window:Function("return this")(),r="function"==typeof requestAnimationFrame?requestAnimationFrame.bind(n):function(t){return setTimeout(function(){return t(Date.now())},1e3/60)},i=["top","right","bottom","left","width","height","size","weight"],s="u">typeof MutationObserver,a=function(){function t(){this.connected_=!1,this.mutationEventsAdded_=!1,this.mutationsObserver_=null,this.observers_=[],this.onTransitionEnd_=this.onTransitionEnd_.bind(this),this.refresh=function(t){var e=!1,o=!1,n=0;function i(){e&&(e=!1,t()),o&&a()}function s(){r(i)}function a(){var t=Date.now();if(e){if(t-n<2)return;o=!0}else e=!0,o=!1,setTimeout(s,20);n=t}return a}(this.refresh.bind(this))}return t.prototype.addObserver=function(t){~this.observers_.indexOf(t)||this.observers_.push(t),this.connected_||this.connect_()},t.prototype.removeObserver=function(t){var e=this.observers_,o=e.indexOf(t);~o&&e.splice(o,1),!e.length&&this.connected_&&this.disconnect_()},t.prototype.refresh=function(){this.updateObservers_()&&this.refresh()},t.prototype.updateObservers_=function(){var t=this.observers_.filter(function(t){return t.gatherActive(),t.hasActive()});return t.forEach(function(t){return t.broadcastActive()}),t.length>0},t.prototype.connect_=function(){o&&!this.connected_&&(document.addEventListener("transitionend",this.onTransitionEnd_),window.addEventListener("resize",this.refresh),s?(this.mutationsObserver_=new MutationObserver(this.refresh),this.mutationsObserver_.observe(document,{attributes:!0,childList:!0,characterData:!0,subtree:!0})):(document.addEventListener("DOMSubtreeModified",this.refresh),this.mutationEventsAdded_=!0),this.connected_=!0)},t.prototype.disconnect_=function(){o&&this.connected_&&(document.removeEventListener("transitionend",this.onTransitionEnd_),window.removeEventListener("resize",this.refresh),this.mutationsObserver_&&this.mutationsObserver_.disconnect(),this.mutationEventsAdded_&&document.removeEventListener("DOMSubtreeModified",this.refresh),this.mutationsObserver_=null,this.mutationEventsAdded_=!1,this.connected_=!1)},t.prototype.onTransitionEnd_=function(t){var e=t.propertyName,o=void 0===e?"":e;i.some(function(t){return!!~o.indexOf(t)})&&this.refresh()},t.getInstance=function(){return this.instance_||(this.instance_=new t),this.instance_},t.instance_=null,t}(),l=function(t,e){for(var o=0,n=Object.keys(e);o<n.length;o++){var r=n[o];Object.defineProperty(t,r,{value:e[r],enumerable:!1,writable:!1,configurable:!0})}return t},c=function(t){return t&&t.ownerDocument&&t.ownerDocument.defaultView||n},u=f(0,0,0,0);function d(t){return parseFloat(t)||0}function p(t){for(var e=[],o=1;o<arguments.length;o++)e[o-1]=arguments[o];return e.reduce(function(e,o){return e+d(t["border-"+o+"-width"])},0)}var h="u">typeof SVGGraphicsElement?function(t){return t instanceof c(t).SVGGraphicsElement}:function(t){return t instanceof c(t).SVGElement&&"function"==typeof t.getBBox};function f(t,e,o,n){return{x:t,y:e,width:o,height:n}}var v=function(){function t(t){this.broadcastWidth=0,this.broadcastHeight=0,this.contentRect_=f(0,0,0,0),this.target=t}return t.prototype.isActive=function(){var t=function(t){if(!o)return u;if(h(t)){var e;return f(0,0,(e=t.getBBox()).width,e.height)}return function(t){var e,o=t.clientWidth,n=t.clientHeight;if(!o&&!n)return u;var r=c(t).getComputedStyle(t),i=function(t){for(var e={},o=0,n=["top","right","bottom","left"];o<n.length;o++){var r=n[o],i=t["padding-"+r];e[r]=d(i)}return e}(r),s=i.left+i.right,a=i.top+i.bottom,l=d(r.width),h=d(r.height);if("border-box"===r.boxSizing&&(Math.round(l+s)!==o&&(l-=p(r,"left","right")+s),Math.round(h+a)!==n&&(h-=p(r,"top","bottom")+a)),(e=t)!==c(e).document.documentElement){var v=Math.round(l+s)-o,m=Math.round(h+a)-n;1!==Math.abs(v)&&(l-=v),1!==Math.abs(m)&&(h-=m)}return f(i.left,i.top,l,h)}(t)}(this.target);return this.contentRect_=t,t.width!==this.broadcastWidth||t.height!==this.broadcastHeight},t.prototype.broadcastRect=function(){var t=this.contentRect_;return this.broadcastWidth=t.width,this.broadcastHeight=t.height,t},t}(),m=function(t,e){var o,n,r,i,s,a=(o=e.x,n=e.y,r=e.width,i=e.height,l(s=Object.create(("u">typeof DOMRectReadOnly?DOMRectReadOnly:Object).prototype),{x:o,y:n,width:r,height:i,top:n,right:o+r,bottom:i+n,left:o}),s);l(this,{target:t,contentRect:a})},g=function(){function t(t,o,n){if(this.activeObservations_=[],this.observations_=new e,"function"!=typeof t)throw TypeError("The callback provided as parameter 1 is not a function.");this.callback_=t,this.controller_=o,this.callbackCtx_=n}return t.prototype.observe=function(t){if(!arguments.length)throw TypeError("1 argument required, but only 0 present.");if(!("u"<typeof Element)&&Element instanceof Object){if(!(t instanceof c(t).Element))throw TypeError('parameter 1 is not of type "Element".');var e=this.observations_;e.has(t)||(e.set(t,new v(t)),this.controller_.addObserver(this),this.controller_.refresh())}},t.prototype.unobserve=function(t){if(!arguments.length)throw TypeError("1 argument required, but only 0 present.");if(!("u"<typeof Element)&&Element instanceof Object){if(!(t instanceof c(t).Element))throw TypeError('parameter 1 is not of type "Element".');var e=this.observations_;e.has(t)&&(e.delete(t),e.size||this.controller_.removeObserver(this))}},t.prototype.disconnect=function(){this.clearActive(),this.observations_.clear(),this.controller_.removeObserver(this)},t.prototype.gatherActive=function(){var t=this;this.clearActive(),this.observations_.forEach(function(e){e.isActive()&&t.activeObservations_.push(e)})},t.prototype.broadcastActive=function(){if(this.hasActive()){var t=this.callbackCtx_,e=this.activeObservations_.map(function(t){return new m(t.target,t.broadcastRect())});this.callback_.call(t,e,t),this.clearActive()}},t.prototype.clearActive=function(){this.activeObservations_.splice(0)},t.prototype.hasActive=function(){return this.activeObservations_.length>0},t}(),b="u">typeof WeakMap?new WeakMap:new e,y=function t(e){if(!(this instanceof t))throw TypeError("Cannot call a class as a function.");if(!arguments.length)throw TypeError("1 argument required, but only 0 present.");var o=new g(e,a.getInstance(),this);b.set(this,o)};["observe","unobserve","disconnect"].forEach(function(t){y.prototype[t]=function(){var e;return(e=b.get(this))[t].apply(e,arguments)}});var w=void 0!==n.ResizeObserver?n.ResizeObserver:y;t.s(["default",0,w])},468364,426710,t=>{"use strict";var e=t.i(191788),o=t.i(610503),n=t.i(251870);function r(t,r,i){(0,e.useEffect)(()=>{let e=new("u"<typeof ResizeObserver?n.default:ResizeObserver)(i?(0,o.default)(r,i,{leading:!0,trailing:!0}):r),s="function"==typeof t?t().current:t?.current;return s&&e&&e.observe(s),()=>{s&&e&&e.unobserve(s)}},[t,r])}t.s(["default",0,r],426710),t.s(["useResizeObserver",0,r],468364)},713584,(t,e,o)=>{"use strict";Object.defineProperty(o,"__esModule",{value:!0}),Object.defineProperty(o,"HeadManagerContext",{enumerable:!0,get:function(){return n}});let n=t.r(741705)._(t.r(191788)).default.createContext({})},894470,(t,e,o)=>{"use strict";Object.defineProperty(o,"__esModule",{value:!0}),Object.defineProperty(o,"warnOnce",{enumerable:!0,get:function(){return n}});let n=t=>{}},203828,(t,e,o)=>{e.exports=t.r(926990)},746857,2621,t=>{"use strict";var e=t.i(191788),o=t.i(879677),n=t.i(203828),r=t.i(519894),i=t.i(391398);let s=(0,e.createContext)({query:{slug:["home"]},asPath:"",pathname:""}),{Provider:a}=s;t.s(["BrowserRouterContext",0,s,"default",0,({value:t,children:e})=>(0,i.jsx)(a,{value:t,children:e})],2621);var l=t.i(222956);t.s(["useAppRouter",0,function(){let t,i,a,c=(0,r.useFeatureFlag)("client-side-routing"),u=(0,n.useRouter)(),d=(t=(0,e.useContext)(s),i=async(t,e,n)=>{let r=(e||t)?.toString(),{scroll:i=!1,shallow:s=!1}=(0,o.default)(n,{});try{return s?window.history.pushState(null,"",r):window.location.assign(r),i&&window.scrollTo(0,0),!0}catch(t){return l.default.error(`Failed to assign ${r} to window.location. Error: ${t}`),!1}},a=async(t,e,n)=>{let r=(e||t)?.toString(),{scroll:i=!1,shallow:s=!1}=(0,o.default)(n,{});try{return s?window.history.replaceState(null,"",r):window.location.replace(r),i&&window.scrollTo(0,0),!0}catch(t){return l.default.error(`Failed to placing ${r} on window.location. Error: ${t}`),!1}},{...t,push:i,replace:a});return c?u:d}],746857)},548817,t=>{"use strict";var e=t.i(462790),o=t.i(442355);t.s(["default",0,function(t){return"number"==typeof t||(0,o.default)(t)&&"[object Number]"==(0,e.default)(t)}])},788664,t=>{"use strict";var e=t.i(959560);let o=(0,t.i(116240).withMiddleware)(e.default,t=>(e,o,n)=>(n.revalidateOnFocus=!1,n.revalidateIfStale=!1,n.revalidateOnReconnect=!1,t(e,o,n)));t.s(["default",0,o])},280108,t=>{"use strict";var e=t.i(317166);t.s(["tokenRefreshMiddleware",0,t=>function(o,n,r){let{isSignedIn:i,ensureTokens:s}=(0,e.useUser)();return t(o,n?async(...t)=>(i&&await s(),n(...t)):null,r)}],280108)},849766,970062,615538,t=>{"use strict";var e=t.i(191788),o=t.i(391398),n=t.i(508259);let r=(0,e.createContext)({error:"",addError:()=>{n.logger.error("ERROR - attempting to call addError in a component that is not the child of a DismissableErrorProvider")},clearError:()=>{n.logger.error("ERROR - attempting to call clearError in a component that is not the child of a DismissableErrorProvider")}}),{Provider:i}=r;t.s(["DismissibleErrorContext",0,r,"default",0,({children:t})=>{let n,[r,s]=(0,e.useState)(""),a={error:r,addError:(0,e.useCallback)(t=>{n&&clearTimeout(n),n=setTimeout(()=>{s("")},5e3),s(t)},[]),clearError:(0,e.useCallback)(()=>s(""),[])};return(0,o.jsx)(i,{value:a,children:t})}],970062),t.s(["useDismissibleError",0,()=>{let{error:t,addError:o,clearError:n}=(0,e.useContext)(r);return{error:t,addError:o,clearError:n}}],849766);var s=t.i(548817),a=t.i(993297),l=t.i(898229);let c={credentials:"include",isLegacyApiEnabled:!0},u={bookmark:"bookmark",follow:"follow"},d={bookmarks:"bookmark",follows:"follow"};async function p(t){let[e,o,r,i]=t,u={...(0,s.default)(r)?{size:r.toString()}:{},...(0,s.default)(o)?{page:o.toString()}:{},...i?{country:i}:{}};try{let{data:{data:t,...o}}=await (0,l.fetchClient)(d[e],{cache:"no-cache",params:u,method:"GET",...c});return{data:("follows"===e?t.map(({episode:t,premiumEpisode:e,id:o,path:n,title:r,indexImage:i,summary:s,topics:a})=>({...t,path:n,title:r,indexImage:i,brand:{id:o,path:n,title:r},premiumEpisode:e,summary:s,topics:a})):t).map(t=>(0,a.transformContent)(t)),...o}}catch(t){return n.logger.error(`Error fetching ${e} list`,t),{data:[],total:0,page:0,pageSize:0}}}async function h(t){let[e,o,r,i,s]=t;if(r)try{let t={id:o,...i&&{subtype:s}},{data:n}=await (0,l.fetchClient)(u[e],{params:t,method:"GET",...c});return n}catch(t){n.logger.error(`Error fetching ${e} status`,t);return}}async function f(...t){let[e,o,n,r,i]=t,s={id:n,...r&&{subtype:i}};return await (0,l.fetchClient)(u[o],{params:s,method:"save"===e?"POST":"DELETE",...c}),{saved:"save"===e,id:n}}t.s(["getBookmarkStatus",0,h,"getBookmarks",0,p,"setBookmarkStatus",0,f],615538)},729685,t=>{"use strict";var e=t.i(746857);t.s(["useCurrentPageUrl",0,()=>{let{asPath:t}=(0,e.useAppRouter)();return window.location.origin?`${window.location.origin}${t}`:""}],729685)},79934,721854,t=>{"use strict";var e=t.i(391398),o=t.i(191788),n=t.i(184919),r=t.i(154738),i=t.i(893409),s=t.i(84541),a=t.i(235680),l=t.i(254765),c=t.i(788664),u=t.i(280108),d=t.i(849766),p=t.i(519894),h=t.i(704570),f=t.i(317166),v=t.i(615538);let m=function(t="bookmark",e,o,r=n.ContentType.Audio){let{id:i,subtype:s}=(0,h.usePageData)(),{isSignedIn:a}=(0,f.useUser)(),l=(0,p.useFeatureFlag)("authentication"),m=(0,p.useFeatureFlag)("bookmarking"),{addError:g}=(0,d.useDismissibleError)(),b=e||i||"",y=o||s,w=r===n.ContentType.Audio,{mutate:_,...x}=(0,c.default)([t,b,a&&l&&("bookmark"!==t||m),w,y],v.getBookmarkStatus,{use:[u.tokenRefreshMiddleware]}),k=e=>()=>_((0,v.setBookmarkStatus)(e,t,b,w,y),{optimisticData:{saved:"save"===e,id:b},populateCache:!0,revalidate:!1,rollbackOnError:!0}).catch(()=>{g(`We could not ${"save"===e?"save":"remove"} this at the moment, try again or come back later.`)});return{data:function(t,e){let{isLoading:o,data:n}=t,{id:r=e,saved:i=!1}=n??{};return{isLoading:o,id:r,saved:i}}(x,b),onSave:k("save"),onRemove:k("remove")}};var g=t.i(729685),b=t.i(167971),y=t.i(606919),w=t.i(564045),_=t.i(21540),x=t.i(318438);function k(t,e){switch(t){case"save":return e?"account:saved-items":"account:saved-items-outlined";case"follow":return e?"actions:checkmark":"actions:add";default:return}}function E(t,e){let o=(0,w.getRunningEnvironment)()===_.RunningEnvironment.LIVE?x.siteLabel.production:x.siteLabel.test;return(0,y.getAuthUrl)(t,{userOrigin:o,ptrt:e})}function $(t,e){return{eventGrouping:t,eventProperties:{item_link:e,group_name:"participate_option"}}}t.s(["getAnalyticsProps",0,$,"getAnchorHref",0,E,"getButtonIcon",0,k],721854);var O=t.i(760814),C=t.i(570549);let S=O.default.div.withConfig({displayName:"SaveButton.styles__UnauthorizedPopoverStyled",componentId:"sc-900f1116-0"})`
  ${({theme:t})=>O.css`
    display: grid;
    row-gap: 16px;
    grid-auto-columns: 1fr;
    min-width: 200px;
    color: ${t.interactive5.onInverseBG.default.value};
  `};
`,B=O.default.span.withConfig({displayName:"SaveButton.styles__UnauthorizedPopoverTitleStyled",componentId:"sc-900f1116-1"})`
  ${({theme:t})=>O.css`
    ${(0,C.applyTypography)(t.generic.description.Regular.bpLarge)};
  `}
`,P=O.default.div.withConfig({displayName:"SaveButton.styles__UnauthorizedPopoverActionsStyled",componentId:"sc-900f1116-2"})`
  ${({theme:t})=>O.css`
    display: flex;
    column-gap: 8px;
    flex-direction: row;
    align-items: center;
    ${(0,C.applyTypography)(t.button.small)};
  `}
`;O.default.div.withConfig({displayName:"SaveButton.styles__SaveButtonTemplateStyled",componentId:"sc-900f1116-3"})`
  min-width: 30vw;
  min-height: 30vh;
  padding-block: 16px;
  display: grid;
  justify-items: center;
  align-items: start;
  background-color: ${({$isInverse:t})=>t?"#000000":"#ffffff"};
`;let I=({action:t="save",variant:o="news",isSelected:n=!1,...r})=>{let i=k(t,n);return(0,e.jsx)(s.default,{withoutPaddingBlock:!0,withoutPaddingInline:!0,type:"news"===o?"unboxed-share":"round",icon:i,"data-action":t,isSelected:n,...r})};t.s(["FollowButtonInner",0,({alignment:t,text:i,withoutText:s,contentId:l,contentSubtype:c,contentType:u=n.ContentType.Audio,isSelected:d,contentUrl:p,avProperties:h,...f})=>{let{data:v,onSave:b,onRemove:y}=m("follow",l,c,u),{saved:w,isLoading:_}=v,[x,k]=(0,o.useState)(!1),E=w?"Following":"Follow",$=(0,g.useCurrentPageUrl)(),O=async t=>{t.stopPropagation(),k(!0),(w?y:b)().then(()=>setTimeout(()=>k(!1),1e3));let e=w?"av_unfollow":"av_follow";window.analytics.sendEvent({eventGrouping:e,eventProperties:{item_link:p?(0,a.getAnalyticsFullUrl)(p):$,...h&&{...h}}})};return!_&&(0,r.default)(w)?null:(0,e.jsx)(I,{action:"follow",variant:"audio",testId:"followButton",disabled:_||x,text:s?"":E,onClick:O,isSelected:w,...f})},"SaveButtonComponent",0,I,"SaveButtonInner",0,({alignment:t,text:i,variant:s="news",withoutText:c,contentId:u,contentUrl:d,isSelected:p,contentSubtype:f,contentType:v=n.ContentType.Audio,avProperties:b,...y})=>{let{data:w,onSave:_,onRemove:x}=m("bookmark",u,f,v),{saved:k,isLoading:E}=w,[$,O]=(0,o.useState)(!1),C=k?"Saved":"Save",{urn:S}=(0,h.usePageData)(),B=(0,g.useCurrentPageUrl)();return!E&&(0,r.default)(k)?null:(0,e.jsx)(I,{action:"save",variant:s,testId:"saveButton",disabled:E||$,text:c?"":C,ariaLabel:c?C:void 0,onClick:t=>{t.stopPropagation(),O(!0),(k?x:_)().then(()=>setTimeout(()=>O(!1),1e3));let e=k?"bookmark_remove":"bookmark_add";window.analytics.sendEvent({eventGrouping:e,eventProperties:{item_link:d?(0,a.getAnalyticsFullUrl)(d):B,item_resource_id:(0,l.getItemResourceId)(u??S,f),...b&&{...b}}})},isSelected:k,...y})},"SaveButtonPopover",0,({alignment:t="bottom-right",action:o="save",isOnLeftEdge:n=!1,withoutText:r=!1,variant:a="news",...l})=>{let{signInUrl:c,registerUrl:u}=(0,f.useUser)(),d=(0,g.useCurrentPageUrl)(),p=`Sign in to ${o} for later`,h=(0,e.jsxs)(S,{children:[(0,e.jsx)(B,{children:p}),(0,e.jsxs)(P,{children:[(0,e.jsx)(i.default,{href:E(c,d),analytics:$("sign_in",E(c,d)),children:(0,e.jsx)(s.default,{text:"Sign In",size:"small",type:"general"})}),(0,e.jsx)("span",{children:"or"}),(0,e.jsx)(i.default,{href:E(u,d),analytics:$("register",E(u,d)),children:(0,e.jsx)(s.default,{text:"Register",size:"small",type:"unboxed-share",isInverse:!0,withoutPaddingInline:!0})})]})]}),v="save"===o?"Save":"Follow";return(0,e.jsx)(b.default,{isInverse:!0,content:h,trigger:"click",alignment:t,isOnLeftEdge:n,children:(0,e.jsx)(I,{action:o,variant:a,testId:"save"===o?"saveButton":"followButton",text:r?"":v,ariaLabel:r?v:void 0,...l})})}],79934)}]);