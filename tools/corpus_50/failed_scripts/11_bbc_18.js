// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0bgaqv~n5zr-k.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0bgaqv~n5zr-k.js:30: SyntaxError (30:10543): identifier starts immediately after numeric literal
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,222009,e=>{"use strict";var t=e.i(760814);e.s(["applyZIndex",0,(e,r=!0,a=!1)=>t.css`
  ${({theme:s})=>t.css`
    z-index: ${s.zIndex[e]} ${a?"!important":""};

    ${r&&t.css`
      * {
        z-index: ${s.zIndex[e]} ${a?"!important":""};
      }
    `};
  `}
`])},117191,e=>{"use strict";var t=e.i(391398),r=e.i(191788),a=e.i(868783),s=e.i(895270),l=e.i(704570),i=e.i(147097),n=e.i(760814),o=e.i(339228);let u=n.css`
  .dotcom-ad {
    max-width: 100%;
    overflow-x: hidden;
  }
`,c=e=>n.css`
  ${({theme:t})=>n.css`
    .dotcom-ad.active {
      padding-top: 15px;
      padding-bottom: 5px;

      ${e?n.css`
            background-color: ${t.advert.onInverse.container.value} !important;
            border-top: 1px solid ${t.advert.onInverse.border.value} !important;
            border-bottom: 1px solid ${t.advert.onInverse.border.value} !important;
          `:n.css`
            border-top: 1px solid ${t.advert.border.value} !important;
            border-bottom: 1px solid ${t.advert.border.value} !important;
          `};
    }
  `};
`,d=n.default.div.withConfig({displayName:"AdSlot.styles__AdSlotContainerStyled",componentId:"sc-4b576bed-0"})`
  ${({theme:e,$isDark:t,$type:r,$hasPlaceholder:a})=>{let s,l;return n.css`
    ${u}

    ${a&&(s="mid"===r||r?.startsWith("mid_"),l="sid"===r||r?.startsWith("sid_"),n.css`
        background-color: ${e.advert.container.value};

        ${l&&n.css`
          max-height: 655px;
        `}

        ${s&&n.css`
          /* - Ad: 250px
           * - dotcom-ad-text-wrapper (25px with -12px margin-top): +13px
           * - dotcom-ad-inner margin-bottom: +8px
           * - Container padding + borders (15px + 5px + 1px + 1px): +22px
           */
          height: 293px;

          ${(0,o.applyStylesForBreakpoints)(n.css`
              height: 293px;
            `,"group4")}

          ${(0,o.applyStylesForBreakpoints)(n.css`
              height: 293px;
            `,"group2")}
        `}

        ${!s&&!l&&n.css`
          height: 278px;

          ${(0,o.applyStylesForBreakpoints)(n.css`
              height: 118px;
            `,"group4")}

          ${(0,o.applyStylesForBreakpoints)(n.css`
              height: 78px;
            `,"group2")}
        `}
      `)};

    ${(()=>{switch(r){case"spo":case"col":return n.css``;case"mid":return n.css`
            ${c(t)};

            ${t?n.css`
                  padding-block: 24px;

                  ${(0,o.applyStylesForBreakpoints)(n.css`
                      padding-block: 16px;
                    `,"group2")}
                `:n.css`
                  margin-block: 48px;

                  ${(0,o.applyStylesForBreakpoints)(n.css`
                      margin-block: 32px;
                    `,"group2")}
                `};
          `;default:return n.css`
            ${c(t)};
          `}})()};
  `}};
`,p=n.default.div.withConfig({displayName:"AdSlot.styles__AdSlotDummyContainerStyled",componentId:"sc-4b576bed-1"})`
  display: contents;

  ${u}
`;function f(e){let[t]=e.split("_");return t}let h=({type:e,sponsorAdTargetingValues:a=null,isFullWidth:n=!0,onAdvertRendered:o,deferRequest:u=!1,forwardedAdRef:c={current:null},showPlaceholder:h=!1,showContainer:m=!0})=>{let{allowAdvertising:g=!0}=(0,l.usePageData)(),v=(0,i.getIsClient)(),y=(0,r.useRef)(null),b=(0,r.useRef)(null),j=(0,s.useDarkMode)(),[k,x]=(0,r.useState)(e),[w,$]=(0,r.useState)(h||e.includes("sid_")),S=()=>{let e=new IntersectionObserver(([t])=>{!t.isIntersecting&&($(!1),b.current&&e.unobserve(b.current))},{root:null,rootMargin:"0px",threshold:0});b.current&&e.observe(b.current)},P=()=>{if(!g)return;let{coll_name:e}=a||{};v&&"col"===k&&(window._ads=window._ads||{colSlots:{},colSlotCount:0},window._ads.colSlots[e]?x(`col_${window._ads.colSlots[e]}`):(window._ads.colSlotCount++,window._ads.colSlots[e]=window._ads.colSlotCount,x(`col_${window._ads.colSlotCount}`))),window.dotcom.cmd.push(()=>{a?window.dotcom.ads.registerSlot(k,a):window.dotcom.ads.registerSlot(k),(o||h)&&window.googletag.cmd.push(()=>{window.googletag.pubads().addEventListener("slotRenderEnded",e=>{let{slot:t,isEmpty:r,size:a}=e;if(t.getSlotElementId().replace("dotcom-slot-","")===k){let[,e]=a??[0,0];o?.(e),r?S():$(!1)}})})})},_=()=>{w&&S()};return((0,r.useImperativeHandle)(c,()=>({requestAd:P,closePlaceholder:_})),(0,r.useEffect)(()=>{if(!g||u)return;P();let e=y.current;return()=>{e&&window.dotcom.cmd.push(()=>{window.dotcom.ads.destroySlot(k)})}},[k,g,u]),g)?(0,t.jsx)(m?d:p,{ref:b,"data-testid":"ad-unit","data-component":"ad-slot",$type:f(e),$isFullWidth:n,$isDark:j,$hasPlaceholder:w,children:(0,t.jsx)("div",{ref:y,"data-testid":`dotcom-${k}`,id:`dotcom-${k}`,className:"dotcom-ad"})}):null};h.displayName="AdSlot";let m=(0,a.withCMSFallback)(h,({type:e,isFullWidth:r=!0})=>(0,t.jsx)(d,{$type:f(e),$isFullWidth:r,$isDark:!1,$hasPlaceholder:!1,"data-component":"ad-slot","data-testid":"ad-unit",children:(0,t.jsx)("div",{"data-testid":`dotcom-${e}`,id:`dotcom-${e}`,className:"dotcom-ad"})}));e.s(["AdSlot",0,h,"default",0,m],117191)},811861,e=>{"use strict";e.s(["default",0,function(e,t,r){for(var a=-1,s=Object(e),l=r(e),i=l.length;i--;){var n=l[++a];if(!1===t(s[n],n,s))break}return e}],811861)},964564,e=>{"use strict";var t,r=e.i(811861),a=e.i(431860),s=e.i(574086),l=(t=function(e,t){return e&&(0,r.default)(e,t,a.default)},function(e,r){if(null==e)return e;if(!(0,s.default)(e))return t(e,r);for(var a=e.length,l=-1,i=Object(e);++l<a&&!1!==r(i[l],l,i););return e});e.s(["default",0,l],964564)},240911,e=>{"use strict";let t="home",r=e=>Array.isArray(e)?e.map(e=>e.replace(".app","")):e.replace(".app","");e.s(["BASE_SLUG",0,t,"getArrayFromSlug",0,(e=t)=>{let a=r(e);return Array.isArray(a)?a:[a]},"getStringFromSlug",0,(e=t,a=!1,s=!1)=>{let l=r(e),i=Array.isArray(l)?l.join("/"):l;return`${a?"/":""}${i}${s?"/":""}`}])},57988,904119,e=>{"use strict";var t=e.i(746857),r=e.i(240911);function a(e){return e.replace(/<\/?[^>]+(>|$)/g,"")}let s=function(e){let[t]=e.split(/[?#]/),s=t.split("/").filter(Boolean).map(e=>{try{let t=decodeURIComponent(e);return a(t)}catch{return a(e)}});return 0===s.length?[r.BASE_SLUG]:s};e.s(["getArrayFromAsPath",0,s],904119),e.s(["useCurrentSlug",0,function(){let{asPath:e}=(0,t.useAppRouter)();return s(e)}],57988)},927119,326790,e=>{"use strict";var t=e.i(746857),r=e.i(704570);function a(){let e=(0,t.useAppRouter)(),{rolexPlaylistPath:a,rolexSponsorClipId:s,rolexSponsorClipIdSummary:l}=(0,r.usePageData)(),i=e.asPath.split("?")[0]===a;return{rolexPath:a||"",isRolexPage:i,rolexClipPid:s||"UNDEFINED-ROLEX-CLIP-PID",rolexSponsorSummary:l||""}}e.s(["default",0,a],326790),e.s(["useRolexData",0,a],927119)},895270,e=>{"use strict";var t=e.i(184919),r=e.i(57988),a=e.i(704570),s=e.i(927119);let l=[t.ContentSubtype.ClipsNews,t.ContentSubtype.ClipsSport,t.ContentSubtype.Reels,t.ContentSubtype.VerticalClipsNews,t.ContentSubtype.VerticalClipsSport,t.ContentSubtype.VerticalReels];e.s(["useDarkMode",0,function(){let{subtype:e}=(0,a.usePageData)(),{isRolexPage:t}=(0,s.useRolexData)(),i=(0,r.useCurrentSlug)(),[n,o]=i,u=2===i.length&&"travel"===n&&"worth-the-trip"===o,c=l.includes(e);return"video"===n||c||t||u}],895270)},751534,e=>{"use strict";e.s(["default",0,function(e,t){if(t)return e.slice();var r=e.length,a=new e.constructor(r);return e.copy(a),a}])},512924,4666,e=>{"use strict";var t=e.i(354842);let r=function(e){var r=new e.constructor(e.byteLength);return new t.default(r).set(new t.default(e)),r};e.s(["default",0,r],4666),e.s(["default",0,function(e,t){var a=t?r(e.buffer):e.buffer;return new e.constructor(a,e.byteOffset,e.length)}],512924)},238244,e=>{"use strict";e.s(["default",0,function(e,t){var r=-1,a=e.length;for(t||(t=Array(a));++r<a;)t[r]=e[r];return t}])},72957,893819,e=>{"use strict";var t=e.i(576061),r=Object.create,a=function(){function e(){}return function(a){if(!(0,t.default)(a))return{};if(r)return r(a);e.prototype=a;var s=new e;return e.prototype=void 0,s}}();e.s(["default",0,a],893819);var s=e.i(441068),l=e.i(122709);e.s(["default",0,function(e){return"function"!=typeof e.constructor||(0,l.default)(e)?{}:a((0,s.default)(e))}],72957)},271342,e=>{"use strict";var t=e.i(127961),r=e.i(423874);e.s(["default",0,function(e,a,s,l){var i=!s;s||(s={});for(var n=-1,o=a.length;++n<o;){var u=a[n],c=l?l(s[u],e[u],u,s,e):void 0;void 0===c&&(c=e[u]),i?(0,r.default)(s,u,c):(0,t.default)(s,u,c)}return s}])},671097,477478,e=>{"use strict";let t=function(e,t,r){switch(r.length){case 0:return e.call(t);case 1:return e.call(t,r[0]);case 2:return e.call(t,r[0],r[1]);case 3:return e.call(t,r[0],r[1],r[2])}return e.apply(t,r)};var r,a,s=Math.max;e.s(["default",0,function(e,r,a){return r=s(void 0===r?e.length-1:r,0),function(){for(var l=arguments,i=-1,n=s(l.length-r,0),o=Array(n);++i<n;)o[i]=l[r+i];i=-1;for(var u=Array(r+1);++i<r;)u[i]=l[i];return u[r]=a(o),t(e,this,u)}}],671097);var l=e.i(403675),i=e.i(255920),n=l.default?function(e,t){return(0,l.default)(e,"toString",{configurable:!0,enumerable:!1,value:function(){return t},writable:!0})}:i.default,o=Date.now,u=(r=0,a=0,function(){var e=o(),t=16-(e-a);if(a=e,t>0){if(++r>=800)return arguments[0]}else r=0;return n.apply(void 0,arguments)});e.s(["default",0,u],477478)},342706,e=>{"use strict";var t=e.i(462790),r=e.i(441068),a=e.i(442355),s=Object.prototype,l=Function.prototype.toString,i=s.hasOwnProperty,n=l.call(Object);e.s(["default",0,function(e){if(!(0,a.default)(e)||"[object Object]"!=(0,t.default)(e))return!1;var s=(0,r.default)(e);if(null===s)return!0;var o=i.call(s,"constructor")&&s.constructor;return"function"==typeof o&&o instanceof o&&l.call(o)==n}])},493332,95854,e=>{"use strict";var t=e.i(255920),r=e.i(671097),a=e.i(477478);e.s(["default",0,function(e,s){return(0,a.default)((0,r.default)(e,s,t.default),e+"")}],493332);var s=e.i(916715),l=e.i(574086),i=e.i(859592),n=e.i(576061);e.s(["default",0,function(e,t,r){if(!(0,n.default)(r))return!1;var a=typeof t;return("number"==a?!!((0,l.default)(r)&&(0,i.default)(t,r.length)):"string"==a&&t in r)&&(0,s.default)(r[t],e)}],95854)},722880,e=>{"use strict";var t=e.i(423874),r=e.i(916715);e.s(["default",0,function(e,a,s){(void 0===s||(0,r.default)(e[a],s))&&(void 0!==s||a in e)||(0,t.default)(e,a,s)}])},567402,e=>{"use strict";var t=e.i(574086),r=e.i(442355);e.s(["default",0,function(e){return(0,r.default)(e)&&(0,t.default)(e)}])},608554,e=>{"use strict";var t=e.i(448356),r=e.i(722880),a=e.i(811861),s=e.i(751534),l=e.i(512924),i=e.i(238244),n=e.i(72957),o=e.i(355803),u=e.i(46315),c=e.i(567402),d=e.i(987227),p=e.i(762211),f=e.i(576061),h=e.i(342706),m=e.i(223547);let g=function(e,t){if(("constructor"!==t||"function"!=typeof e[t])&&"__proto__"!=t)return e[t]};var v=e.i(271342),y=e.i(21869);let b=function(e,t,a,b,j,k,x){var w=g(e,a),$=g(t,a),S=x.get($);if(S)return void(0,r.default)(e,a,S);var P=k?k(w,$,a+"",e,t,x):void 0,_=void 0===P;if(_){var C=(0,u.default)($),I=!C&&(0,d.default)($),A=!C&&!I&&(0,m.default)($);(P=$,C||I||A)?(0,u.default)(w)?P=w:(0,c.default)(w)?P=(0,i.default)(w):I?(_=!1,P=(0,s.default)($,!0)):A?(_=!1,P=(0,l.default)($,!0)):P=[]:(0,h.default)($)||(0,o.default)($)?(P=w,(0,o.default)(w))?P=(0,v.default)(w,(0,y.default)(w)):(!(0,f.default)(w)||(0,p.default)(w))&&(P=(0,n.default)($)):_=!1}_&&(x.set($,P),j(P,$,b,k,x),x.delete($)),(0,r.default)(e,a,P)};e.s(["default",0,function e(s,l,i,n,o){s!==l&&(0,a.default)(l,function(a,u){if(o||(o=new t.default),(0,f.default)(a))b(s,l,u,i,e,n,o);else{var c=n?n(g(s,u),a,u+"",s,l,o):void 0;void 0===c&&(c=a),(0,r.default)(s,u,c)}},y.default)}],608554)},344948,e=>{"use strict";var t=e.i(493332),r=e.i(95854);e.s(["default",0,function(e){return(0,t.default)(function(t,a){var s=-1,l=a.length,i=l>1?a[l-1]:void 0,n=l>2?a[2]:void 0;for(i=e.length>3&&"function"==typeof i?(l--,i):void 0,n&&(0,r.default)(a[0],a[1],n)&&(i=l<3?void 0:i,l=1),t=Object(t);++s<l;){var o=a[s];o&&e(t,o,s,i)}return t})}])},834020,e=>{"use strict";var t=e.i(445950),r=e.i(744153),a=e.i(355803),s=e.i(46315),l=r.default?r.default.isConcatSpreadable:void 0;let i=function(e){return(0,s.default)(e)||(0,a.default)(e)||!!(l&&e&&e[l])};e.s(["default",0,function e(r,a,s,l,n){var o=-1,u=r.length;for(s||(s=i),n||(n=[]);++o<u;){var c=r[o];a>0&&s(c)?a>1?e(c,a-1,s,l,n):(0,t.default)(n,c):l||(n[n.length]=c)}return n}],834020)},953928,e=>{"use strict";e.s(["default",0,function(e,t,r,a){for(var s=e.length,l=r+(a?1:-1);a?l--:++l<s;)if(t(e[l],l,e))return l;return -1}])},217515,552291,17688,e=>{"use strict";var t=e.i(428311),r=e.i(953928);let a=function(e){return e!=e},s=function(e,t,r){for(var a=r-1,s=e.length;++a<s;)if(e[a]===t)return a;return -1},l=function(e,t){return!!(null==e?0:e.length)&&(t==t?s(e,t,0):(0,r.default)(e,a,0))>-1};e.s(["default",0,l],552291);let i=function(e,t,r){for(var a=-1,s=null==e?0:e.length;++a<s;)if(r(t,e[a]))return!0;return!1};e.s(["default",0,i],17688);var n=e.i(102705),o=e.i(632893),u=e.i(77643);let c=function(e,r,a,s){var c=-1,d=l,p=!0,f=e.length,h=[],m=r.length;if(!f)return h;a&&(r=(0,n.default)(r,(0,o.default)(a))),s?(d=i,p=!1):r.length>=200&&(d=u.default,p=!1,r=new t.default(r));e:for(;++c<f;){var g=e[c],v=null==a?g:a(g);if(g=s||0!==g?g:0,p&&v==v){for(var y=m;y--;)if(r[y]===v)continue e;h.push(g)}else d(r,v,s)||h.push(g)}return h};var d=e.i(493332),p=e.i(567402),f=(0,d.default)(function(e,t){return(0,p.default)(e)?c(e,t):[]});e.s(["default",0,f],217515)},939648,e=>{"use strict";e.s(["HEADER_COLLAPSED_HEIGHT",0,64,"HEADER_DEFAULT_HEIGHT",0,80,"HEADER_HEIGHT_MOBILE",0,48])},973471,e=>{"use strict";e.s(["getFr",0,e=>"number"==typeof e?`repeat(${e}, 1fr)`:e])},108019,e=>{"use strict";var t=e.i(760814),r=e.i(339228),a=e.i(973471);let s=[6,5,4,3,2,1],l="0 16px",i="0 auto",n={none:0,s:"16px",m:"24px",l:"32px",xl:"40px"},o=["fullWidth","mobileFullWidth","wide","hero"],u=t.default.div.withConfig({displayName:"Container.styles__ContainerStyled",componentId:"sc-d16fcddf-0"})`
  ${({$marginBottom:e,$marginTop:u,$columns:c,$type:d="contained"})=>t.css`
    position: relative;
    box-sizing: border-box;
    display: grid;
    gap: 16px;
    margin: ${(function(e){switch(e){case"fullWidth":return l;case"withoutMargin":return 0;default:return i}})(d)};
    width: ${(function(e){switch(e){case"fullWidth":case"withoutMargin":return"auto";case"callout":return"826px";case"wide":return"1248px";case"hero":return"932px";case"mobileFullWidth":case"contained":return"722px"}})(d)};

    ${(0,r.applyStylesForBreakpoints)(t.css`
        margin: ${"fullWidth"===d||"wide"===d?l:i};
        width: ${"fullWidth"===d||"wide"===d?"auto":"728px"};
      `,"group5")};

    ${(0,r.applyStylesForBreakpoints)(t.css`
        margin: ${l};
        width: auto;
      `,"group3")};

    ${(0,r.applyStylesForBreakpoints)(t.css`
        margin: ${o.includes(d)?0:l};
        width: auto;
      `,"group2")};

    ${(({$marginBottom:e,$marginTop:s,$columns:l,groups:i})=>t.css`
  ${i.map(i=>(0,r.applyStylesForBreakpoints)(t.css`
        ${l?.length&&!!l[i-1]&&t.css`
          grid-template-columns: ${(0,a.getFr)(l?.[i-1])};
        `}
        ${s?.length&&!!s[i-1]&&t.css`
          margin-top: ${n[s[i-1]]};
        `}
        ${e?.length&&!!e[i-1]&&t.css`
          margin-bottom: ${n[e[i-1]]};
        `}
      `,`group${i}`))}
`)({groups:s,$marginTop:u,$marginBottom:e,$columns:c})}
  `}
`;e.s(["ContainerStyled",0,u])},194182,(e,t,r)=>{t.exports=e.r(161457)},396866,e=>{"use strict";var t=e.i(391398),r=e.i(191788),a=e.i(194182),s=e.i(868783),l=e.i(797065);let i=(0,r.memo)(({source:e,...t})=>((0,r.useEffect)(()=>{if(e){let{id:r,src:a,onReady:s,onLoad:i,onError:n}=l.SCRIPT_DICTIONARY[e],{onLoad:o}=t;if(document.getElementById(r))s?.();else{let e=document.createElement("script");e.setAttribute("src",a),e.setAttribute("async","true"),e.setAttribute("id",r),e.setAttribute("type","text/javascript"),e.onload=()=>{i?.(),o?.()},n&&(e.onerror=n),document.head.appendChild(e)}}else{let{id:e,src:r,onReady:a,onLoad:s,onError:l}=t;if(e)if(document.getElementById(e))a?.();else{let t=document.createElement("script");t.setAttribute("async","true"),t.setAttribute("id",e),t.setAttribute("type","text/javascript"),r&&t.setAttribute("src",r),s&&(t.onload=s),l&&(t.onerror=l),document.head.appendChild(t)}}},[]),null)),n=(0,r.memo)((0,s.withCMSFallback)(({source:e,innerHTML:r,...s})=>{let i=e?l.SCRIPT_DICTIONARY[e]:{};return(0,t.jsx)(a.default,{async:!0,...i,...s,children:r})},i));e.s(["default",0,n],396866)},494373,e=>{"use strict";e.i(258069),e.i(898229);let t={us:["us","as","gu","mp","pr","vi"],au:["au","cc","cx"]},r=Object.values(t).flat();e.s(["COUNTRY_GB",0,"GB","COUNTRY_UK",0,"uk","getWntvRegion",0,e=>{if(!e)return null;for(let[r,a]of Object.entries(t))if(a.includes(e))return r;return null},"isWntvCountry",0,e=>!!e&&r.includes(e)])},234589,e=>{"use strict";e.s(["default",0,function(e){var t=null==e?0:e.length;return t?e[t-1]:void 0}])},491536,e=>{"use strict";e.s(["Embed",()=>p,"EmbedStory",()=>h,"default",()=>f],491536);var t=e.i(391398),r=e.i(786025),a=e.i(746857),s=e.i(938779),l=e.i(964564);let i=function(e,t){var r=[];return(0,l.default)(e,function(e,a,s){t(e,a,s)&&r.push(e)}),r};var n=e.i(740889),o=e.i(46315),u=e.i(234589),c=e.i(508259);let d=(e,t)=>{if("object"==typeof e&&null!==e){if(t in e)return e[t];for(let r in e)if(Object.prototype.hasOwnProperty.call(e,r)){let a=d(e[r],t);if(a)return a}}return null},p=({model:e,testId:l})=>{let{query:p}=(0,a.useAppRouter)(),f=function(e,t){let{provider:r,blocks:a,locator:l}=e;switch(r){case"telescope-vote":return function(e,t,r){try{let a=(0,u.default)(t.split(":")),{model:s}=e.find(({type:e})=>"aresTelescope"===e),{isSignInRequired:l,wid:i}=s;return[{type:"aresTelescope",model:{id:a,isTest:r,wid:i,isSignInRequired:l}}]}catch(e){return c.logger.error(`Error getting telescope blocks: ${e}`),[]}}(a,l,!!t);case"visual-journalism":return function(e){try{var t;let[{model:{outputs:r}}]=e,[{model:a}]=(t=({type:e})=>"embed"===e,((0,o.default)(r)?s.default:i)(r,(0,n.default)(t,3))),{oembed:l}=a,{html:u}=l;return[{type:"include",model:{html:u,type:"vj"}}]}catch(e){return c.logger.error(`Error getting vj include blocks: ${e}`),[]}}(a);case"flourish-visualisation":case"flourish-story":try{let[{model:e}]=a,t=d(e,"html")||"",[,r]=t.match(/src="(http.*?)"/)||[],s=r?t.replace(r,`${r}?auto=1`):t;return[{type:"include",model:{html:s,type:"customEmbedded",prerequisites:()=>{window.addEventListener("message",e=>{try{let{sender:t="",method:a="",context:s="",height:l=0,src:i=""}=JSON.parse(e.data),n=t.toLowerCase().includes("flourish"),o=a.toLowerCase().includes("resize"),u=s.toLowerCase().includes("iframe"),c=i.includes(r);if(n&&o&&u&&l>0&&c){let e=document.querySelectorAll(`iframe[src*="${r}"]`),[t]=Array.from(e),a=Number(t.getAttribute("height")),s=Math.ceil(l);a!==s&&t.setAttribute("height",s.toString())}}catch(e){c.logger.error(`Message event data is not JSON so could not be parsed: ${e}`)}})}}}]}catch(e){return c.logger.error(`Error getting flourish blocks: ${e}`),[]}case"riddle":try{let[{model:{blocks:e}}]=a,[{model:{oembed:t}}]=e,{html:r}=t;return[{type:"include",model:{html:r,type:"vj"}}]}catch(e){return c.logger.error(`Error getting vj include riddle blocks: ${e}`),[]}default:return a}}(e,p.mode?.toString().toLowerCase()==="testdata");return(0,t.jsx)("div",{"data-testid":l,children:(0,t.jsx)(r.default,{blocks:f})})},f=p,h=e=>(0,t.jsx)(p,{type:"embed",model:e})},786025,119081,793897,714047,581221,53083,950489,743718,342485,957977,784421,315529,403052,767768,530342,e=>{"use strict";e.s(["default",()=>Q],786025);var t=e.i(391398);e.s(["ContentBlockProvider",()=>J,"default",()=>X],530342);var r=e.i(191788),a=e.i(491536);e.s(["default",()=>f],793897);var s=e.i(895270);let l=(0,r.createContext)(!0),{Provider:i}=l,n=({value:e,children:r})=>(0,t.jsx)(i,{value:e,children:r});function o(){return(0,r.useContext)(l)}e.s(["FlowElementsProvider",0,n,"default",0,o],119081);var u=e.i(760814),c=e.i(339228),d=e.i(570549);let p=u.default.h1.withConfig({displayName:"Headline.styles__HeadlineStyled",componentId:"sc-6b3bb442-0"})(({theme:e,$level:t,$isInverse:r})=>u.css`
    color: ${r?e.text.onInverseBG.default.value:e.text.default.value};

    ${()=>{switch(t){case 1:return u.css`
            ${(0,d.applyTypography)(e.headline.large.bpLarge)};
            ${(0,c.applyStylesForBreakpoints)((0,d.applyTypography)(e.headline.large.bpSmall),"group2")};
          `;case 2:return u.css`
            ${(0,d.applyTypography)(e.headline.small.bpLarge)};
            ${(0,c.applyStylesForBreakpoints)((0,d.applyTypography)(e.headline.small.bpSmall),"group2")};
          `;default:return u.css`
            ${(0,d.applyTypography)(e.mainSectionHeading.bpLarge)}
            ${(0,c.applyStylesForBreakpoints)((0,d.applyTypography)(e.mainSectionHeading.bpSmall),"group2")};
          `}}}
  `),f=({model:{blocks:e,level:r=1},testId:a})=>{let l=(0,s.useDarkMode)();return(0,t.jsx)(n,{value:!1,children:(0,t.jsx)(p,{as:`h${r}`,"data-testid":a,$level:r,$isInverse:l,children:(0,t.jsx)(Q,{blocks:e})})})};e.s(["default",()=>h],714047);let h=({testId:e,model:{blocks:r}})=>(0,t.jsx)("div",{"data-testid":e,children:(0,t.jsx)(Q,{blocks:r})});var m=e.i(184919),g=e.i(519894),v=e.i(704570),y=e.i(808824),b=e.i(450228),j=e.i(120012);let k=({model:{emphasiseImage:e,blocks:r,isFullHeight:a},captionOverlay:s,showCredit:l=!0,isCalloutImage:i=!1,isInverse:n,testId:o=`${e?"hero-":""}image`})=>{let{subtype:u}=(0,v.usePageData)(),c=(0,g.useFeatureFlag)("legacy-article-rendering-logic"),d=(0,g.useFeatureFlag)("features-double-column"),p=u===m.ContentSubtype.Features&&d,f=u===m.ContentSubtype.News,h=r.find(e=>"rawImage"===e.type);if(!h?.model?.locator)return null;let k="ic"===h.model.originCode,x=(0,y.getAltTextString)(r),w=i?(0,y.getCalloutImageUrlTemplate)(h):k?(0,y.getFeaturesImageUrlTemplate)(h):(0,y.getImageUrlTemplate)(h),$=(0,y.getCopyrightHolderString)(h,e),S=($?`${$} `:"")+x,P=x?.includes("grey line")||h.model.height<10;return(0,t.jsxs)(j.ImageCardStyled,{"data-testid":o,$isFullHeight:!!a,$isEmphasized:!!e,$withNegativeMargin:!c||p||f,children:[(0,t.jsx)(b.default,{imageUrlTemplate:w,alt:S,cardType:"article",webpSupport:!i,isInverse:n}),l&&!P&&$&&(0,t.jsx)(j.CreditStyled,{children:$}),s]})};e.s(["default",0,k],581221);var x=e.i(240914);e.s(["default",()=>A],53083);var w=e.i(879677),$=e.i(546795),S=e.i(235680),P=e.i(120928),_=e.i(772701),C=e.i(924257);let I=u.default.a.withConfig({displayName:"LinkUrl.styles__LinkUrlStyled",componentId:"sc-f4e3b82f-0"})`
  ${({theme:e,$isFlowElementsEnabled:t,$isInverse:r})=>u.css`
    text-decoration: underline;
    color: ${r?e.text.onInverseBG.default.value:e.text.default.value};

    ${t&&u.css`
      ${(0,d.applyTypography)(e.linksblockitem.bpLarge)};
      ${(0,c.applyStylesForBreakpoints)(u.css`
          ${(0,d.applyTypography)(e.linksblockitem.bpSmall)};
        `,"group1","group2")};
    `};
  `}
`,A=({testId:e,model:{blocks:a,...l}})=>{let i=(0,r.useRef)(null),n=(0,s.useDarkMode)(),u=(0,w.default)(l.locator,""),c=o(),d=(0,_.isExternalLink)(u),p=(0,C.useExternalTarget)(u),f=a[0]?.model.text,h="string"==typeof u&&u.startsWith("#"),m=u.trim().toLowerCase().replace(/\s+/g,"-"),g=(0,r.useCallback)(()=>{let e=d&&!(0,P.isBBCExternal)(u)?"click_exit":"click_action",t=`LinkURL - ${f}`;window.analytics.sendEvent({eventGrouping:e,eventProperties:{item_name:t||"link",item_type:"link_url_link",item_link:d?u:(0,S.getAnalyticsFullUrl)(u),item_text:f}})},[d,f,u]);return(0,t.jsx)(I,{target:p,onClick:g,"data-testid":e,href:h?m:(0,$.appendQueryParamsToUrl)(u),ref:i,$isFlowElementsEnabled:c,$isInverse:n,children:(0,t.jsx)(Q,{blocks:a})})};e.s(["default",()=>F],950489);let E=u.default.li.withConfig({displayName:"ListItem.styles__ListItemStyled",componentId:"sc-cb54891-0"})`
  ${({theme:e})=>u.css`
    color: ${e.text.default.value};
    font-weight: inherit;
  `}
`,F=({testId:e,model:{blocks:r}})=>{let a=r.some(({type:e})=>"urlLink"===e);return(0,t.jsx)(n,{value:a,children:(0,t.jsx)(E,{"data-testid":e,children:(0,t.jsx)(Q,{blocks:r})})})};e.s(["default",()=>O],743718);let L=u.default.ul.withConfig({displayName:"List.styles__ListStyled",componentId:"sc-70c6f140-0"})`
  ${({theme:e,$isSummary:t,$isOrdered:r})=>u.css`
    color: ${e.text.default.value};
    flex-direction: column;
    list-style-type: ${r?"decimal":"disc"};
    padding-left: 28px;
    display: flex;
    gap: 12px;

    ${(0,d.applyTypography)(t?e.generic.info1.emphasised.bpLarge:e.bodyCopy.default.bpLarge)};

    ${(0,c.applyStylesForBreakpoints)(u.css`
        ${(0,d.applyTypography)(t?e.generic.info1.emphasised.bpSmall:e.bodyCopy.default.bpSmall)};
      `,"group2")}

    ${t&&u.css`
      background: ${e.container.onDefaultBG.value};
      padding: 24px 24px 24px 16px;

      > * {
        margin-left: 16px;
      }
    `};
  `}
`,O=({testId:e,type:r,model:{blocks:a,isSummary:s=!1,isOrdered:l="orderedList"===r}})=>(0,t.jsx)(n,{value:!1,children:(0,t.jsx)(L,{"data-testid":e,as:l?"ol":"ul",$isSummary:s,$isOrdered:l,children:(0,t.jsx)(Q,{blocks:a})})});e.s(["default",()=>T],957977);let R=u.default.p.withConfig({displayName:"Paragraph.styles__ParagraphStyled",componentId:"sc-ffb5f5ba-0"})`
  ${({theme:e,$isInverse:t=!1})=>u.css`
    color: ${t?e.text.onInverseBG.default.value:e.text.default.value};
    ${(0,d.applyTypography)(e.bodyCopy.default.bpLarge)};
    ${(0,c.applyStylesForBreakpoints)(u.css`
        ${(0,d.applyTypography)(e.bodyCopy.default.bpSmall)};
      `,"group1","group2")}
  `}
`;e.s(["ParagraphStyled",0,R],342485);let T=({testId:e,model:{blocks:r}})=>{let a=o(),l=(0,s.useDarkMode)();return a?(0,t.jsx)(R,{"data-testid":e,$isInverse:l,children:(0,t.jsx)(Q,{blocks:r})}):(0,t.jsx)(Q,{blocks:r})};var B=e.i(108019),D=e.i(965951);let U=({testId:e,model:{blocks:r}})=>{let a=r.find(({model:e})=>"plain-html"===e.renditionType),s=a?.model?.embeddableContent;return(0,t.jsx)(t.Fragment,{children:s&&(0,t.jsx)(B.ContainerStyled,{$type:"contained","data-testid":e,children:(0,t.jsx)(D.IncludeWithScript,{html:s})})})};e.s(["default",0,U],784421);var q=e.i(508745);let M={bold:"b",italic:"i"},N=u.default.span.withConfig({displayName:"TextFragment.styles__TextFragmentStyled",componentId:"sc-99e7c69b-0"})`
  ${(0,c.applyStylesForBreakpoints)(u.css`
      /* word-break: break-word is deprecated but required for BBCX-3310 */
      word-break: break-word;
    `,"group2")};
  ${({attribute:e})=>{switch(e){case"bold":return u.css`
          font-weight: 600;
        `;case"italic":return u.css`
          font-style: italic;
        `}}}
`,W=({model:{text:e,attributes:r}})=>{let a=e.replace(/current_year/g,new Date().getFullYear().toString());return r?.length?(0,t.jsx)(t.Fragment,{children:r.reduce((e,r)=>(0,t.jsx)(N,{id:a.trim().toLowerCase().replace(/\s+/g,"-"),as:M[r],attribute:r,children:e}),(0,t.jsx)(t.Fragment,{children:a}))}):(0,t.jsx)(t.Fragment,{children:a})};e.s(["default",0,W],315529),e.s(["default",()=>G],403052);let G=({model:{blocks:e}})=>(0,t.jsx)(Q,{blocks:e});var z=e.i(508259);let H=({model:e})=>{let{outputs:r=[]}=e;try{let[{model:e}]=r.filter(({type:e})=>"embed"===e),{oembed:a}=e,{html:s}=a;return(0,t.jsx)(x.default,{type:"include",model:{html:s,type:"vj"}})}catch(e){return z.logger.error(`Error getting vj include blocks: ${e}`),null}};e.s(["default",0,H],767768);let Y={"vdj-embed":H,aresTelescope:q.default,embed:a.default,fragment:W,headline:f,idt2:h,image:k,include:x.default,listItem:F,orderedList:O,paragraph:T,renditions:U,subheadline:f,text:G,unorderedList:O,urlLink:A},K=(0,r.createContext)(Y),{Provider:V}=K,J=({children:e,value:r})=>(0,t.jsx)(V,{value:r,children:e}),X=()=>(0,r.useContext)(K),Q=({blocks:e=[],isInverse:r})=>{let a=X();return(0,t.jsx)(t.Fragment,{children:e.map(({type:e,model:s},l)=>{let i=a[e];return i?(0,t.jsx)(i,{type:e,model:s,isInverse:r},l):null})})}},449492,e=>{"use strict";e.s(["AUDIO_SLUG",0,"audio","EARLY_PROGRESS",0,10,"FULL_PROGRESS",0,100,"LATE_PROGRESS",0,90,"SOUNDS_SLUG",0,"sounds"])},264215,e=>{"use strict";var t=e.i(449492);e.s(["calculateDisplayProgress",0,(e,r)=>{if(!r||!e)return 0;let a=e/r*100;return a>=t.LATE_PROGRESS?t.FULL_PROGRESS:Math.max(a,t.EARLY_PROGRESS)},"extractAudioIndexImage",0,e=>{if(!e?.contents)return;let[t]=e.contents.filter(({type:e})=>"audio-brand"===e||"audio-series"===e||"audio-episode"===e);if(t)return"audio-episode"===t.type?t?.model?.blocks?.[0]?.model?.indexImage:t?.model?.indexImage},"getRemainingTime",0,(e,r)=>{let a=Math.max(e*t.EARLY_PROGRESS/100,r),s=r>=1,l=s?e-a:e,i=Math.floor(l/3600),n=Math.round(l%3600/60),o="";return i>0&&(o+=`${i} hr${i>1?"s":""}`),n>0&&(o+=`${o.length?" ":""}${n} min${n>1?"s":""}`),s&&o&&(o+=" left"),o}])},105271,313646,752108,161772,e=>{"use strict";let t=function(e){let t=Math.floor(e/3600),r=Math.floor(e%3600/60),a=e%60;return["PT",t>0?`${t}H`:"",r>0?`${r}M`:"",a>0||!t&&!r?`${a}S`:""].filter(Boolean).join("")};e.s(["secondsToISO8601",0,t],313646);let r="1280x720";e.s(["getBaseVideoObjectProps",0,function(e,a){let{title:s,synopses:l,imageUrl:i="",versions:n=[],releaseDate:o}=e,{durationISO8601:u,duration:c,availableFrom:d}=n[0]||{},p=o||d||a;return{name:s,description:l?.short||l?.medium||l?.long||"",...i?{thumbnailUrl:i.replace("{recipe}",r).replace("1920xn",r)}:{},...p?{uploadDate:new Date(p).toISOString().slice(0,10)}:{},...u||c?{duration:u??t(c)}:{}}}],105271);var a=e.i(391398),s=e.i(958678),l=e.i(191788);class i extends l.Component{state={hasError:!1};static getDerivedStateFromError(){return{hasError:!0}}render(){return this.state.hasError?null:this.props.children}}e.s(["default",0,i],752108),e.s(["default",0,e=>{let t={"@context":"https://schema.org","@type":"VideoObject",...e};return(0,a.jsx)(i,{children:(0,a.jsx)(s.default,{children:(0,a.jsx)("script",{type:"application/ld+json","data-schema":"video-object",dangerouslySetInnerHTML:{__html:JSON.stringify(t)}})})})}],161772)},701420,e=>{"use strict";e.s(["default",0,function(e){for(var t=-1,r=null==e?0:e.length,a=0,s=[];++t<r;){var l=e[t];l&&(s[a++]=l)}return s}])},188005,e=>{"use strict";var t=e.i(834020);let r=function(e){return(null==e?0:e.length)?(0,t.default)(e,1):[]};var a=e.i(671097),s=e.i(477478);e.s(["default",0,function(e){return(0,s.default)((0,a.default)(e,void 0,r),e+"")}],188005)},325735,664386,53581,e=>{"use strict";var t=e.i(428311),r=e.i(552291),a=e.i(17688),s=e.i(77643),l=e.i(156624);let i=function(){};e.s(["default",0,i],664386);var n=e.i(101e3),o=l.default&&1/(0,n.default)(new l.default([,-0]))[1]==1/0?function(e){return new l.default(e)}:i;e.s(["default",0,function(e,l,i){var u=-1,c=r.default,d=e.length,p=!0,f=[],h=f;if(i)p=!1,c=a.default;else if(d>=200){var m=l?null:o(e);if(m)return(0,n.default)(m);p=!1,c=s.default,h=new t.default}else h=l?[]:f;e:for(;++u<d;){var g=e[u],v=l?l(g):g;if(g=i||0!==g?g:0,p&&v==v){for(var y=h.length;y--;)if(h[y]===v)continue e;l&&h.push(v),f.push(g)}else c(h,v,i)||(h!==f&&h.push(v),f.push(g))}return f}],325735);var u=e.i(946497);function c(e){let t=RegExp("^/","i");return e.replace(t,"")}e.s(["cleanPathString",0,c,"transformMediaBlock",0,e=>{let{model:t}=e,{blocks:r=[]}=t,[a]=r.filter(({type:e})=>"media"===e),[s]=r.filter(({type:e})=>"aresMedia"===e);(function(e){if(e){let{model:{blocks:t}}=e,[r]=t.filter(({type:e})=>"mediaMetadata"===e),[a]=t.filter(({type:e})=>"image"===e);if(r&&a){let[e]=a.model.blocks.filter(({type:e})=>"rawImage"===e),{model:{locator:t}}=e;Object.assign(r.model,{imageUrl:`${u.iChefFeaturesTemplate}ic/1920xn/${c(t)}`})}}})(a),function(e){if(e){let{model:{blocks:t}}=e;Object.assign(e,{type:"media"});let[r]=t.filter(({type:e})=>"aresMediaMetadata"===e);if(r){let{model:{imageUrl:e}}=r;Object.assign(r,{type:"mediaMetadata"}),Object.assign(r.model,{imageUrl:e?`https://${e}`:e})}}}(s)}],53581)},530815,e=>{"use strict";var t=e.i(823575),r=e.i(519894);e.s(["useIsWithinSubscriptionWindow",0,function(e){return(0,r.useFeatureFlag)("audio-windowing")&&(0,t.isWithinSubscriptionWindow)(e)}],530815)},291246,e=>{"use strict";var t=e.i(391398),r=e.i(191788),a=e.i(746857),s=e.i(396866);let l=(0,r.createContext)([!1]),{Provider:i}=l;e.s(["AdsServiceContext",0,l,"default",0,({children:e,value:r})=>{let[,l]=r,{query:n}=(0,a.useAppRouter)(),o="true"===n["ads-test"]?"adsServiceTest":"adsService",u=async()=>{l(await window.dotcom.ads.enabled())};return(0,t.jsxs)(i,{value:r,children:[(0,t.jsx)(s.default,{strategy:"beforeInteractive",source:o,onReady:u}),e]})}])},287988,e=>{"use strict";e.s(["BOOKMARKS_SLUG",0,"saved"])},232489,e=>{"use strict";var t=e.i(606919),r=e.i(287988),a=e.i(147097),s=e.i(318438);e.s(["getHref",0,(e,l,i="")=>{if(!(0,a.getIsClient)())return"";let n=window.location.origin,o="https://www.bbc.com"===n?s.siteLabel.production:s.siteLabel.test,u=`${n}${i}`;switch(l){case"saved_items":return`${n}/${r.BOOKMARKS_SLUG}`;case"manage_subscription":return`${n}/managesubscription`;case"subscribe":return`${n}/subscribe`;case"sign_out":return(0,t.getAuthUrl)(e,{userOrigin:o});case"settings":return(0,t.getAuthUrl)(e,{userOrigin:o,ptrt:u,web:"true"});default:return(0,t.getAuthUrl)(e,{userOrigin:o,ptrt:u})}}])},276045,e=>{"use strict";var t=e.i(191788),r=e.i(879677),a=e.i(788664),s=e.i(494373),l=e.i(519894),i=e.i(704570),n=e.i(898229);e.s(["useWorldNewsData",0,function(){let{country:e="",worldNewsTvPath:o,worldNewsTvScheduleId:u,worldNewsFullScheduleUrl:c=""}=(0,i.usePageData)(),d=(0,s.getWntvRegion)(e),p=(0,s.isWntvCountry)(e),f=(0,l.useFeatureFlag)("legacy-api"),h=(0,l.useFeatureFlag)(`wntv-${d}`),m=(0,l.useFeatureFlag)(`wntv-${d}-preroll-ad`),g=p&&h,v=(0,t.useCallback)(async t=>{let{data:r}=await (0,n.fetchClient)(t,{isLegacyApiEnabled:f,...f?{headers:new Headers({country:e})}:{params:new URLSearchParams({country:e})}});return r},[e,f]),y=(0,a.default)(g?"schedule":null,v,{refreshInterval:3e5});return{isWntvEnabled:g,isWntvPrerollAdEnabled:p&&m,worldNewsData:y,worldNewsTvPath:(0,r.default)(o,""),worldNewsServiceId:(0,r.default)(u,""),worldNewsFullScheduleUrl:c}}],276045)},648761,e=>{e.v(t=>Promise.all(["static/chunks/0n..hexfw6r85.js"].map(t=>e.l(t))).then(()=>t(493594)))},828805,e=>{e.v(t=>Promise.all(["static/chunks/18bztvpdorkth.js"].map(t=>e.l(t))).then(()=>t(879466)))},812937,e=>{e.v(t=>Promise.all(["static/chunks/04~phyu35bukp.js"].map(t=>e.l(t))).then(()=>t(485683)))},515824,e=>{e.v(t=>Promise.all(["static/chunks/0oa-3~kt0oc.y.js"].map(t=>e.l(t))).then(()=>t(411236)))},525705,e=>{e.v(t=>Promise.all(["static/chunks/0c.-4-v.ron6s.js"].map(t=>e.l(t))).then(()=>t(113847)))},771284,e=>{e.v(t=>Promise.all(["static/chunks/0wq3k9h~~y7lq.js"].map(t=>e.l(t))).then(()=>t(504127)))},64214,e=>{e.v(t=>Promise.all(["static/chunks/0uscll2qjruw-.js"].map(t=>e.l(t))).then(()=>t(945578)))},991855,e=>{e.v(t=>Promise.all(["static/chunks/048r7jt81apow.js"].map(t=>e.l(t))).then(()=>t(405067)))},582626,e=>{e.v(t=>Promise.all(["static/chunks/0~7whk_iu6auj.js"].map(t=>e.l(t))).then(()=>t(482608)))},34479,e=>{e.v(t=>Promise.all(["static/chunks/0yuh-~t-ppktm.js"].map(t=>e.l(t))).then(()=>t(742862)))},253584,e=>{e.v(t=>Promise.all(["static/chunks/0oeiln2dry2bs.js"].map(t=>e.l(t))).then(()=>t(83621)))},179938,e=>{e.v(t=>Promise.all(["static/chunks/0fufp61de_dnj.js","static/chunks/04x.wea_ofqc1.js"].map(t=>e.l(t))).then(()=>t(935664)))},29455,e=>{e.v(t=>Promise.all(["static/chunks/08wvw0ew1oxyl.js"].map(t=>e.l(t))).then(()=>t(416090)))},209509,e=>{e.v(t=>Promise.all(["static/chunks/0ob09zq7h3o9a.js"].map(t=>e.l(t))).then(()=>t(556831)))},881178,e=>{e.v(t=>Promise.all(["static/chunks/0.gu_l8v2fg11.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(541099)))},935046,e=>{e.v(t=>Promise.all(["static/chunks/114qfgqxr~rs..js"].map(t=>e.l(t))).then(()=>t(376411)))},423182,e=>{e.v(t=>Promise.all(["static/chunks/04_rrh.j6.wba.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(46385)))},156025,e=>{e.v(t=>Promise.all(["static/chunks/189ddeg.g88vk.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(714830)))},963281,e=>{e.v(t=>Promise.all(["static/chunks/01mbhqyo8el6g.js"].map(t=>e.l(t))).then(()=>t(233061)))},171427,e=>{e.v(t=>Promise.all(["static/chunks/11.ol.633rnru.js"].map(t=>e.l(t))).then(()=>t(622702)))},855479,e=>{e.v(t=>Promise.all(["static/chunks/02xyfoe1v.vkw.js"].map(t=>e.l(t))).then(()=>t(398144)))},517492,e=>{e.v(t=>Promise.all(["static/chunks/02_si-48hosy6.js"].map(t=>e.l(t))).then(()=>t(593624)))},106835,e=>{e.v(t=>Promise.all(["static/chunks/15fx-mnk-fd3_.js"].map(t=>e.l(t))).then(()=>t(617864)))},239272,e=>{e.v(t=>Promise.all(["static/chunks/0l9e975hn3qlt.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(502341)))},48292,e=>{e.v(t=>Promise.all(["static/chunks/06hyjndl19~94.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(282676)))},748588,e=>{e.v(t=>Promise.all(["static/chunks/0zm-lheg_tx40.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(140108)))},965517,e=>{e.v(t=>Promise.all(["static/chunks/10_i5he9yu7in.js"].map(t=>e.l(t))).then(()=>t(299514)))},952340,e=>{e.v(t=>Promise.all(["static/chunks/0txknei83fj9t.js"].map(t=>e.l(t))).then(()=>t(417473)))},412203,e=>{e.v(t=>Promise.all(["static/chunks/0w54l~99pq3b9.js","static/chunks/04x.wea_ofqc1.js"].map(t=>e.l(t))).then(()=>t(461239)))},791844,e=>{e.v(t=>Promise.all(["static/chunks/13-6wni42i8w~.js"].map(t=>e.l(t))).then(()=>t(926404)))},423501,e=>{e.v(t=>Promise.all(["static/chunks/0gzrdzszlnzn8.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(231311)))},544130,e=>{e.v(t=>Promise.all(["static/chunks/05lv.lafamleg.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(484112)))},631060,e=>{e.v(t=>Promise.all(["static/chunks/10hoqpjgo64ve.js"].map(t=>e.l(t))).then(()=>t(685098)))},612575,e=>{e.v(t=>Promise.all(["static/chunks/0346g9x2um2sk.js"].map(t=>e.l(t))).then(()=>t(257203)))},112905,e=>{e.v(t=>Promise.all(["static/chunks/0f~4ninsysq8j.js"].map(t=>e.l(t))).then(()=>t(325461)))},139296,e=>{e.v(t=>Promise.all(["static/chunks/0.gv32.3c3alt.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(710853)))},497333,e=>{e.v(t=>Promise.all(["static/chunks/137r~sep7ktph.js"].map(t=>e.l(t))).then(()=>t(993518)))},19108,e=>{e.v(t=>Promise.all(["static/chunks/0.ljxbvkfar_b.js"].map(t=>e.l(t))).then(()=>t(757795)))},559958,e=>{e.v(t=>Promise.all(["static/chunks/0y~~ced92.7dy.js"].map(t=>e.l(t))).then(()=>t(58795)))},925136,e=>{e.v(t=>Promise.all(["static/chunks/0ytzzvo05kh87.js"].map(t=>e.l(t))).then(()=>t(68882)))},989792,e=>{e.v(t=>Promise.all(["static/chunks/0opw_xg3g7u_f.js"].map(t=>e.l(t))).then(()=>t(916507)))},629479,e=>{e.v(t=>Promise.all(["static/chunks/0f-tn0hhjg4e3.js"].map(t=>e.l(t))).then(()=>t(307488)))},587329,e=>{e.v(t=>Promise.all(["static/chunks/0r-xplh.6.-03.js","static/chunks/0_a80-qmpyc3s.js"].map(t=>e.l(t))).then(()=>t(878642)))},576337,e=>{e.v(t=>Promise.all(["static/chunks/0-e.cy8zqdh4a.js"].map(t=>e.l(t))).then(()=>t(580134)))},524769,e=>{e.v(t=>Promise.all(["static/chunks/0ru39~cyp3o5w.js"].map(t=>e.l(t))).then(()=>t(731360)))},233880,e=>{e.v(t=>Promise.all(["static/chunks/0owrc5b1v-1-1.js"].map(t=>e.l(t))).then(()=>t(723966)))},580778,e=>{e.v(t=>Promise.all(["static/chunks/03kvauii_dre9.js"].map(t=>e.l(t))).then(()=>t(177170)))},176096,e=>{e.v(t=>Promise.all(["static/chunks/0obowjy3199.0.js"].map(t=>e.l(t))).then(()=>t(964284)))},684958,e=>{e.v(t=>Promise.all(["static/chunks/0gf8rb9ae2e1n.js"].map(t=>e.l(t))).then(()=>t(208405)))},646790,e=>{e.v(t=>Promise.all(["static/chunks/127xbfgjo2hre.js"].map(t=>e.l(t))).then(()=>t(621743)))},704815,e=>{e.v(t=>Promise.all(["static/chunks/01x3du7rb0d0u.js"].map(t=>e.l(t))).then(()=>t(340986)))},98934,e=>{e.v(t=>Promise.all(["static/chunks/09rk~ly2q1buz.js"].map(t=>e.l(t))).then(()=>t(700930)))},762970,e=>{e.v(t=>Promise.all(["static/chunks/0vk1uaeuiijir.js","static/chunks/10.~qslroat7t.js"].map(t=>e.l(t))).then(()=>t(343854)))},593201,e=>{e.v(t=>Promise.all(["static/chunks/0uhpbvd40ldiy.js"].map(t=>e.l(t))).then(()=>t(846310)))},211169,e=>{e.v(t=>Promise.all(["static/chunks/0rcd3t2i3-4oi.js"].map(t=>e.l(t))).then(()=>t(230230)))},445290,e=>{e.v(t=>Promise.all(["static/chunks/0cex8cov-ho1q.js"].map(t=>e.l(t))).then(()=>t(924189)))},871926,e=>{e.v(t=>Promise.all(["static/chunks/17tnt7xeo5jb1.js"].map(t=>e.l(t))).then(()=>t(995919)))},439890,e=>{e.v(t=>Promise.all(["static/chunks/12sshwfi~3pg4.js"].map(t=>e.l(t))).then(()=>t(511310)))},922605,e=>{e.v(t=>Promise.all(["static/chunks/0qc7ilezzs-aa.js"].map(t=>e.l(t))).then(()=>t(748558)))},260421,e=>{e.v(t=>Promise.all(["static/chunks/0j4.u3hkc8at0.js"].map(t=>e.l(t))).then(()=>t(47375)))},967106,e=>{e.v(t=>Promise.all(["static/chunks/0i4yw6faulc.d.js"].map(t=>e.l(t))).then(()=>t(766583)))},272637,e=>{e.v(t=>Promise.all(["static/chunks/11y8wgngij2cr.js"].map(t=>e.l(t))).then(()=>t(329301)))},717929,e=>{e.v(t=>Promise.all(["static/chunks/0r8vc4ddrhs3e.js"].map(t=>e.l(t))).then(()=>t(701066)))},739128,e=>{e.v(t=>Promise.all(["static/chunks/0bnb4dpxfk787.js"].map(t=>e.l(t))).then(()=>t(91973)))},611005,e=>{e.v(t=>Promise.all(["static/chunks/0h8_.kjr.j1ps.js"].map(t=>e.l(t))).then(()=>t(549362)))},506839,e=>{e.v(t=>Promise.all(["static/chunks/087~h7u0q296x.js"].map(t=>e.l(t))).then(()=>t(713866)))}]);