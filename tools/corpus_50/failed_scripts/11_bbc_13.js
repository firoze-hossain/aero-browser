// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/16l9ajuruelh8.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/16l9ajuruelh8.js:24: SyntaxError (24:12): identifier starts immediately after numeric literal
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,542383,825893,e=>{"use strict";var t=e.i(191788),a=e.i(391398),s=e.i(480495),n=e.i(317166),i=e.i(830945);let o=(0,t.createContext)({dotcom:{isConsentReady:!1,hasFullSourcepointConsent:!1,hasTaboolaConsent:!1,hasChartbeatConsent:!1,hasOptimizelyConsent:!1},account:{hasPersonalizedContentConsent:!1}}),{Provider:r}=o;e.s(["UserConsentContext",0,o,"UserConsentProvider",0,({children:e})=>{let[o,l]=(0,t.useState)(!1),[d,c]=(0,t.useState)(!1),[p,u]=(0,t.useState)(!1),[g,m]=(0,t.useState)(!1),[h,y]=(0,t.useState)(!1),[v,f]=(0,t.useState)(!1),{isSignedIn:b}=(0,n.useUser)();return(0,t.useEffect)(()=>{let e=()=>{window.removeEventListener("ngas:consentReady",e),l(!0),c(window?.dotcom?.consent?.sp===2),m(window.dotcom.consent.gppApplies?2===window.dotcom.consent.sp:!!window.dotcom.consent.gdprApplies&&!!window.dotcom.consent.vendor.taboola),y(!window.dotcom.consent.gdprApplies||window.dotcom.consent?.vendorCustom?.chartbeat===!0),f(!window.dotcom.consent.gdprApplies||window.dotcom.consent?.vendorCustom?.optimizely===!0)};return window?.dotcom?.consent?.consentReady?e():window.addEventListener("ngas:consentReady",e),()=>window.removeEventListener("ngas:consentReady",e)},[]),(0,t.useEffect)(()=>{try{if(b&&d){let e=String((0,s.getCookie)(i.USER_ID)),{ep:t}=JSON.parse(atob(e));u(!!t)}else u(d)}catch{u(d)}},[d,b]),(0,a.jsx)(r,{value:{dotcom:{isConsentReady:o,hasFullSourcepointConsent:d,hasTaboolaConsent:g,hasChartbeatConsent:h,hasOptimizelyConsent:v},account:{hasPersonalizedContentConsent:p}},children:e})}],825893),e.s(["useConsent",0,function(){return(0,t.useContext)(o)}],542383)},852827,e=>{"use strict";var t=e.i(508259),a=e.i(898229);let s={credentials:"include",isLegacyApiEnabled:!0},n="heartbeat";async function i(e){let{isFetchAllowed:i,ids:o=[]}=e,r=o?.map(e=>({id:e,offset:0}));if(!i||!o.length)return r;let l=new URLSearchParams;o.forEach(e=>l.append("id",e));let d={cache:"no-cache",params:l,method:"GET",paramsHaveIdenticalKeys:o.length>1,...s};try{if(1===o.length){let{data:e}=await (0,a.fetchClient)(n,d);return[e]}{let{data:e}=await (0,a.fetchClient)(n,d);return e}}catch(e){return t.logger.error("Error attempting to get media progress: ",JSON.stringify(e)),r}}let o=async(e,i)=>{try{let t=((e,t)=>{var a;if(a=e,Math.floor(a.currentTime)%30!=0)return!1;let s=t[0].model.blocks[0].model.blocks[0].model,n=s.versions[0],i=new URLSearchParams;return i.append("action","started"),i.append("versionPid",n.versionId),i.append("offset",Math.round(e.currentTime).toString()),i.append("id",s.id),i})(e,i);if(!1===t)return;await (0,a.fetchClient)(n,{cache:"no-cache",params:t,method:"POST",...s})}catch(e){t.logger.error("Error attempting to set media progress: ",e)}};e.s(["getMediaProgress",0,i,"setLFVMediaProgress",0,function(e){return async function(i){try{let{versions:t}=e,[{versionId:o}]=t,r=new URLSearchParams;r.append("action","started"),r.append("versionPid",o),r.append("offset",Math.round(i.currentTime).toString()),r.append("id",e.id),await (0,a.fetchClient)(n,{cache:"no-cache",params:r,method:"POST",...s})}catch(e){t.logger.error("Error attempting to set LFV media progress: ",e)}}},"setMediaProgress",0,o])},937515,497030,94930,745853,e=>{"use strict";var t=e.i(391398);let a=(e,t)=>{if(!Array.isArray(e))return 0;let[{offset:a=0}={}]=e.filter(e=>e.id===t);return a};function s(e,t,s){return{...e,progress:a(t,s)}}e.s(["extendMetadata",0,s,"getMediaOffsetFromProgress",0,a],497030);let n=e=>e.map(({id:e=""})=>e).filter(Boolean);e.s(["getIdsFromContent",0,n],94930);var i=e.i(788664),o=e.i(280108),r=e.i(519894),l=e.i(317166),d=e.i(852827);let c=function(e=[]){let{isSignedIn:t}=(0,l.useUser)(),a=(0,r.useFeatureFlag)("authentication"),{data:s=[]}=(0,i.default)({isFetchAllowed:t&&a,ids:e},d.getMediaProgress,{use:[o.tokenRefreshMiddleware]});return s};e.s(["useMediaProgress",0,c],745853);var p=e.i(554692),u=e.i(760814),g=e.i(339228);let m=u.default.div.withConfig({displayName:"Massachusetts.styles__MassachusettsContainerStyled",componentId:"sc-bf2d27d-0"})`
  display: grid;
  row-gap: 24px;

  ${(0,g.applyStylesForBreakpoints)(u.css`
      row-gap: 16px;
    `,"group2")};
`,h=({content:e=[],testId:a="massachusetts",onCardClick:i})=>{let o=c(n(e));return(0,t.jsx)(m,{"data-testid":`${a}`,children:e.map((a,n)=>{let{type:r,id:l,metadata:d,...c}=a,u=s(d,o,l);return(0,t.jsx)(p.default,{id:l,type:"lancaster",...c,metadata:u,hideBottomBorder:n===e.length-1,itemPosition:n,onClick:()=>i?.(a,n),...n===e.length-1?{isLastCard:!0}:{}},n)})})};e.s(["Massachusetts",0,h,"default",0,h],937515)},109072,e=>{"use strict";var t=e.i(760814);e.s(["addHoverState",0,function(e){return t.css`
    @media (hover: hover) {
      &:hover {
        ${e};
      }
    }
  `}])},249356,e=>{"use strict";var t=e.i(977546);e.s(["default",0,function(e,a){return(0,t.default)(e,a)}])},548241,524431,e=>{"use strict";var t=e.i(391398),a=e.i(191788),s=e.i(937515),n=e.i(235680),i=e.i(520087),o=e.i(542383),r=e.i(519894),l=e.i(704570),d=e.i(227162),c=e.i(395497);let p={"Facebook.ActionSource":"website","Facebook.EventSourceUrl":"https://www.bbc.com"},u=function(){let e=(0,r.useFeatureFlag)("mparticle-sdk"),t=d.appConfig.getValue(c.ConfigSettings.MparticleKey),{country:s}=(0,l.usePageData)(),{dotcom:{hasFullSourcepointConsent:n}}=(0,o.useConsent)();return(0,a.useCallback)((a,o,r)=>{e&&t&&("us"===s||"ca"===s)&&n&&(i.default.logEvent(a,i.default.EventType.Other,{source:"piano",eventName:a,page:window.location.toString(),referrer:document.referrer,userAgent:navigator.userAgent,...o},p),r?.forceUpload&&i.default.upload())},[e,t,s,n])};e.s(["useLogMparticleEvent",0,u],524431);var g=e.i(249356);function m(e){return`tabpanel-${e}`}var h=e.i(760814);let y=h.default.div.withConfig({displayName:"TabPanel.styles__TabPanelStyled",componentId:"sc-ac3b66d4-0"})`
  ${({$isActive:e})=>h.css`
    ${!e&&h.css`
      display: none;
    `};
  `};
`,v=(0,a.memo)(({tabName:e,isActive:a,children:s})=>(0,t.jsx)(y,{role:"tabpanel",id:m(e),"aria-labelledby":`tab-${e}`,$isActive:a,children:s}),function({children:e,...t},{children:a,...s}){return(0,g.default)(t,s)&&(0,g.default)(e,a)});var f=e.i(109072),b=e.i(570549);let x=h.default.button.withConfig({displayName:"TabList.styles__TabButtonStyled",componentId:"sc-a10e8206-0"})`
  ${({theme:e,$isActive:t})=>h.css`
    padding-inline: 8px;
    padding-block: 15px;
    position: relative;
    ${(0,b.applyTypography)(e.nav.topbar.level1.default)};

    ${(0,f.addHoverState)(h.css`
      cursor: pointer;
      background-color: ${e.tabs.hover.inverse.background.value};
    `)};

    ${t&&h.css`
      &::after {
        position: absolute;
        content: '';
        bottom: 0;
        left: 0;
        right: 0;
        width: 100%;
        height: 4px;
        background-color: ${e.tabs.selected.inverse.stroke.value};
      }
    `};
  `};
`,w=h.default.div.withConfig({displayName:"TabList.styles__TabListStyled",componentId:"sc-a10e8206-1"})`
  ${({theme:e})=>h.css`
    display: inline-flex;
    color: ${e.tabs.default.inverse.content.content.value};
  `};
`,S=({tabName:e,isActive:a,onClick:s})=>{let n=`tab-${e}`,i=m(e);return(0,t.jsx)(x,{id:n,role:"tab","aria-selected":a,"aria-controls":i,onClick:()=>!a&&s(e),$isActive:a,...a?{}:{tabIndex:-1},children:e})},$=({tabs:e,activeTab:s,onTabClick:n})=>{let i=(0,a.useRef)(null);return(0,t.jsx)(w,{ref:i,role:"tablist",onKeyDown:({key:e,target:t})=>{let{current:a}=i;if(a&&t instanceof HTMLButtonElement){let{nextElementSibling:s,previousElementSibling:n}=t;switch(e){case"ArrowRight":return s&&s.focus();case"ArrowLeft":return n&&n.focus();case"Home":{let{firstElementChild:e}=a;return e&&e.focus()}case"End":{let{lastElementChild:e}=a;return e&&e.focus()}}}},children:e.map(e=>(0,t.jsx)(S,{tabName:e,isActive:e===s,onClick:n},e))})};var C=e.i(339228);let j=h.default.div.withConfig({displayName:"Tabs.styles__TabsStyled",componentId:"sc-a6f3457c-0"})`
  display: grid;
  row-gap: 24px;

  ${(0,C.applyStylesForBreakpoints)(h.css`
      row-gap: 16px;
    `,"group2")};
`,P=({activeTab:e,onSelectTab:a,tabs:s,children:n})=>{let i=Array.from(s);return(0,t.jsxs)(j,{children:[i.length>1?(0,t.jsx)($,{activeTab:e,tabs:i,onTabClick:a}):null,n]})},A=h.default.div.withConfig({displayName:"DetailsTab.styles__DetailsTabStyled",componentId:"sc-870edce0-0"})`
  display: grid;
  ${({$centered:e,theme:t})=>e?`
    place-items: center;
    min-height: 128px;

  `:`
    grid-template-columns: repeat(2, 1fr);
    grid-template-rows: minmax(0, min-content) repeat(auto-fill, minmax(0, 1fr));
    row-gap: 32px;
    column-gap: 32px;
  `}

  ${(0,C.applyStylesForBreakpoints)(h.css`
      grid-template-columns: 1fr;
    `,"group2")};
`,k=h.default.div.withConfig({displayName:"DetailsTab.styles__DetailsTabItemStyled",componentId:"sc-870edce0-1"})`
  ${({$variant:e="primary",$rowSpan:t,$withNestedItems:a})=>h.css`
    display: grid;
    grid-auto-rows: min-content;

    ${a?h.css`
          row-gap: 12px;
        `:h.css`
          row-gap: ${"primary"===e?"8px":"4px"};
        `};

    ${t&&h.css`
      grid-row: span ${t};
    `};

    ${(0,C.applyStylesForBreakpoints)(h.css`
        grid-row: span 1;
        ${a&&h.css`
          row-gap: 16px;
        `};
      `,"group2")};
  `};
`,T=h.default.h3.withConfig({displayName:"DetailsTab.styles__DetailsTabHeadingStyled",componentId:"sc-870edce0-2"})`
  ${({theme:e,$variant:t="primary"})=>h.css`
    ${"primary"===t?h.css`
          text-transform: uppercase;
          ${(0,b.applyTypography)(e.sectionTitle.bpLarge)};
          color: ${e.text.onInverseBG.default.value};
        `:h.css`
          text-transform: capitalize;
          ${(0,b.applyTypography)(e.longFormVideo.details.bpLarge)};
          color: ${e.text.onInverseBG.lowEmpasis.value};

          ${(0,C.applyStylesForBreakpoints)(h.css`
              ${(0,b.applyTypography)(e.longFormVideo.details.bpSmall)};
            `,"group2")};
        `};
  `};
`,B=h.default.p.withConfig({displayName:"DetailsTab.styles__DetailsTabValueStyled",componentId:"sc-870edce0-3"})`
  ${({theme:e,$noDetails:t})=>h.css`
    ${t?h.css`
          ${(0,b.applyTypography)(e.generic.info1.default.bpLarge)};
          color: ${e.button.general.disabled.inverse.content.value};
          ${(0,C.applyStylesForBreakpoints)(h.css`
              ${(0,b.applyTypography)(e.generic.info1.default.bpSmall)};
            `,"group2")};
        `:h.css`
          ${(0,b.applyTypography)(e.longFormVideo.details.bpLarge)};
          color: ${e.text.onInverseBG.default.value};
          ${(0,C.applyStylesForBreakpoints)(h.css`
              ${(0,b.applyTypography)(e.longFormVideo.details.bpSmall)};
            `,"group2")};
        `}
    display: grid;
    row-gap: 16px;
  `};
`,I=({contributors:e,distributionCompany:a,productionCompany:s})=>{let n=Array.isArray(a)?a.join(", "):a,i=e.reduce((e,{name:t,role:a="cast"})=>({...e,[a]:[...e[a]||[],t]}),{}),o=e&&e.length>0,r=!!s;return o||r||n?(0,t.jsxs)(A,{children:[o&&(0,t.jsxs)(k,{$rowSpan:2,$withNestedItems:!0,children:[(0,t.jsx)(T,{children:"Contributors"}),(0,t.jsx)(B,{as:"div",children:Object.entries(i).sort().map(([e,a],s)=>(0,t.jsxs)(k,{$variant:"secondary",children:[(0,t.jsx)(T,{$variant:"secondary",as:"h4",children:`${!(a.length>1)||"cast"===e?e:`${e}s`}:`}),(0,t.jsx)(B,{children:a.join(", ")})]},s))})]}),r&&(0,t.jsxs)(k,{children:[(0,t.jsx)(T,{children:"Series Production Company"}),(0,t.jsx)(B,{children:s})]})]}):(0,t.jsx)(A,{$centered:!0,children:(0,t.jsx)(B,{$noDetails:!0,children:"No details available for this content"})})};e.s(["default",0,({episodes:e,isSubscriptionAllowed:i,seriesName:o,seasonNumber:r,...l})=>{let d=i?["Episodes","Details"]:["Details"],[c]=d,p=new Set(d),[g,m]=(0,a.useState)(c),h=e.map(e=>(function(e,t,a){let s,{id:n,title:i,path:o,indexImage:r,episodeNumber:l,duration:d,durationFormatted:c,rating:p,releaseDate:u,description:g}=e,m=`${t} Season ${a} Episode ${l}`,h={...r,model:{blocks:{...r?.model?.blocks,altText:m}}};return{id:n,title:i,href:o,type:"lancaster",metadata:{cardType:"lancaster",contentType:"video",duration:d,durationFormatted:c,rating:p,lastUpdated:((s=new Date(u)).setDate(s.getDate()+1),s.setUTCHours(0,0,0),s.getTime())},image:h,episodeNumber:l,description:g?.shortDescription||g?.mediumDescription||g?.longDescription||""}})(e,o,r)),y=u();return(0,t.jsxs)(P,{tabs:p,activeTab:g,onSelectTab:e=>m(e),children:[(0,t.jsx)(v,{tabName:"Episodes",isActive:"Episodes"===g,children:(0,t.jsx)(s.default,{content:h,onCardClick:(e,t)=>{y("docs.episode.select",{title:e.title,page:window.location.toString(),url:(0,n.getAnalyticsFullUrl)(e.href),itemPosition:t+1,referrer:document.referrer,userAgent:navigator.userAgent},{forceUpload:!0})}})}),(0,t.jsx)(v,{tabName:"Details",isActive:"Details"===g,children:(0,t.jsx)(I,{...l})})]})}],548241)},202680,964191,296601,48397,193783,e=>{"use strict";var t=e.i(391398),a=e.i(191788);let s=e=>{let t=new URL(window.location.href);return t.searchParams.set("page",String(e)),t.toString()};e.s(["appendPageQueryParamToUrl",0,s],964191);var n=e.i(760814),i=e.i(570549);let o=n.default.div.withConfig({displayName:"Pagination.styles__PaginationStyled",componentId:"sc-3094f74e-0"})`
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
`,r=n.default.span.withConfig({displayName:"Pagination.styles__PaginationPlaceholderStyled",componentId:"sc-3094f74e-1"})`
  ${({theme:e,$isInverse:t})=>n.css`
    min-width: 44px;
    display: inline-flex;
    justify-content: center;
    box-sizing: border-box;
    color: ${t?e.pagination.default.inverse.content.value:e.interactiveInnner.onDefaultBG.value};
    ${(0,i.applyTypography)(e.button.regular)};
  `}
`,l=n.default.div.withConfig({displayName:"Pagination.styles__MobileTextStyled",componentId:"sc-3094f74e-2"})`
  ${({theme:e,$isInverse:t})=>n.css`
    color: ${t?e.pagination.default.inverse.content.value:e.pagination.default.normal.content.value};
    ${(0,i.applyTypography)(e.button.regular)};
    padding: 13px;
    margin-right: 4px;
  `}
`;e.s(["MobileTextStyled",0,l,"PaginationPlaceholderStyled",0,r,"PaginationStyled",0,o],296601);var d=e.i(893409),c=e.i(109072);let p=(0,n.css)(({theme:e,$isActive:t,$isDisabled:a,$isInverse:s})=>n.css`
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    min-width: 44px;
    height: 44px;
    padding-inline: 12px;
    color: ${s?e.pagination.default.inverse.content.value:e.pagination.default.normal.content.value};
    background-color: ${s?e.interactive2.onInverseBG.default.value:e.interactive2.onDefaultBG.default.value};

    ${(0,i.applyTypography)(e.button.regular)};
    ${(0,c.addHoverState)(n.css`
      cursor: pointer;
    `)};

    &:hover {
      background-color: ${s?e.interactive2.onInverseBG.hovered.value:e.interactive2.onDefaultBG.hovered.value};
      color: ${s?e.pagination.hover.inverse.content.value:e.pagination.hover.normal.content.value};
    }

    ${a&&n.css`
      pointer-events: none;
      background-color: ${s?e.interactive2.onInverseBG.default.value:e.interactive2.onDefaultBG.default.value};
      color: ${s?e.pagination.disabled.inverse.content.value:e.pagination.disabled.normal.content.value};
    `}

    ${t&&n.css`
      color: ${s?e.pagination.focus.inverse.content.value:e.pagination.focus.normal.content.value};
      background-color: ${s?e.interactive2.onInverseBG.pressed.value:e.interactive2.onDefaultBG.pressed.value};
    `};
  `),u=n.default.button.withConfig({displayName:"PaginationButton.styles__PaginationButtonStyled",componentId:"sc-c649ee72-0"})`
  ${p};
`,g=n.default.a.withConfig({displayName:"PaginationButton.styles__PaginationAnchorStyled",componentId:"sc-c649ee72-1"})`
  text-decoration: none;
  ${p};
`;e.s(["PaginationAnchorStyled",0,g,"PaginationButtonStyled",0,u],48397);let m=(0,a.memo)(e=>{let{href:a="",title:s,isActive:n,isDisabled:i,isInverse:o,onClick:r,children:l}=e,c={$isActive:n,$isDisabled:i,$isInverse:o};return r?(0,t.jsx)(u,{title:s,"aria-label":s,"aria-disabled":i,"aria-current":n?"page":void 0,onClick:r,disabled:i,...c,children:l}):(0,t.jsx)(d.default,{href:a,styledAnchor:g,styledAnchorProps:{...c,title:s,"aria-label":s,"aria-disabled":i,"aria-current":n?"page":void 0},children:l})});e.s(["default",0,m],193783);let h=(0,a.memo)(({isInverse:e})=>(0,t.jsx)(r,{$isInverse:e,children:"..."}));e.s(["DesktopPaginationBody",0,({currentPage:e,onPageChange:a,pageCount:n,pageNumbers:i,isInverse:o})=>{let{0:r,[i.length-1]:l}=i;return(0,t.jsxs)(t.Fragment,{children:[1!==r&&(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(m,{href:s(1),isInverse:o,isActive:!1,isDisabled:!1,title:"Go to page 1",...a?{onClick:()=>a(1)}:{},children:1}),(0,t.jsx)(h,{isInverse:o})]}),i.map(n=>(0,t.jsx)(m,{href:s(n),isInverse:o,isActive:e===n,isDisabled:!1,title:`Go to page ${n}`,...a?{onClick:()=>a(n)}:{},children:n.toString()},n)),l!==n&&(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(h,{isInverse:o}),(0,t.jsx)(m,{href:s(n),isInverse:o,isActive:!1,isDisabled:!1,title:`Go to page ${n}`,...a?{onClick:()=>a(n)}:{},children:n.toString()})]})]})},"MobilePaginationBody",0,({currentPage:e,pageCount:a,isInverse:s})=>(0,t.jsx)(l,{"data-testid":"pagination-mobile",$isInverse:s,children:`Page ${e} of ${a}`}),"PaginationPlaceholder",0,h],202680)},297302,e=>{"use strict";var t=e.i(391398),a=e.i(191788);e.s(["withNextDynamic",0,function(e){let s=(0,a.createContext)({}),{Provider:n}=s,i=e(()=>(0,a.useContext)(s));return e=>(0,t.jsx)(n,{value:e,children:(0,t.jsx)(i,{...e})})}],297302)},686764,e=>{"use strict";e.s(["default",0,({condition:e,wrapper:t,children:a})=>e?t(a):a])},459949,162644,818883,e=>{"use strict";var t=e.i(391398),a=e.i(168489),s=e.i(297302),n=e.i(893409),i=e.i(686764),o=e.i(79934);let r=({variant:e="news",action:a="save",text:s="Save",iconPosition:n="right",...i})=>(0,t.jsx)(o.SaveButtonComponent,{disabled:!0,variant:e,action:a,text:s,iconPosition:n,...i});var l=e.i(746857),d=e.i(704570),c=e.i(167971),p=e.i(490602),u=e.i(760814),g=e.i(339228),m=e.i(84541),h=e.i(567290);let y=(0,u.default)(m.default).withConfig({displayName:"SocialSharePopover.styles__VideoSocialShareButtonStyled",componentId:"sc-4998b4eb-0"})`
  min-width: unset;

  ${h.ButtonText} {
    display: none;
  }
  ${(0,g.applyStylesForBreakpoints)(u.css`
      min-width: 126px;

      ${h.ButtonText} {
        display: inline-block;
      }
    `,"group2")};
`,v=({title:e,avProperties:a,contentTopic:s})=>{let{asPath:n}=(0,l.useAppRouter)(),{id:i=""}=(0,d.usePageData)(),o=(0,p.getSocialPopoverContent)(n,!0,e,!0,i,s,a);return(0,t.jsx)(c.default,{content:o,alignment:"bottom-left",children:(0,t.jsx)(y,{isInverse:!0,size:"large",iconPosition:"left",testId:"socialShareTriggerButton",type:"round",icon:"social:share",text:"Share"})})};e.s(["default",0,v],162644);var f=e.i(570549);let b=u.default.div.withConfig({displayName:"SeriesCtas.styles__SeriesCtasStyled",componentId:"sc-bca9824d-0"})`
  display: flex;
  column-gap: 16px;

  ${(0,g.applyStylesForBreakpoints)(u.css`
      display: grid;
      row-gap: 12px;
    `,"group2")};
`,x=(0,u.default)(m.default).withConfig({displayName:"SeriesCtas.styles__SeriesCtasButtonStyled",componentId:"sc-bca9824d-1"})`
  width: 248px;
  height: 44px;

  ${(0,g.applyStylesForBreakpoints)(u.css`
      width: 203px;
    `,"group3")};

  ${(0,g.applyStylesForBreakpoints)(u.css`
      width: 100%;
    `,"group2")};
`,w=u.default.div.withConfig({displayName:"SeriesCtas.styles__SeriesCtasExtraActionsStyled",componentId:"sc-bca9824d-2"})`
  display: flex;
  column-gap: 8px;

  button[data-component='series-ctas-save-trigger'] {
    min-width: 44px;
  }

  > button[data-component='series-ctas-save-trigger'] span[data-testid='button-text'],
  > div[id='popover-wrapper']
    > div[id='popover-trigger']
    > button[data-component='series-ctas-save-trigger']
    span[data-testid='button-text'] {
    display: none;
  }

  ${(0,g.applyStylesForBreakpoints)(u.css`
      padding-block: 4px 0;
      column-gap: 4px;

      > button[data-component='series-ctas-save-trigger'] span[data-testid='button-text'],
      > div[id='popover-wrapper']
        > div[id='popover-trigger']
        > button[data-component='series-ctas-save-trigger']
        span[data-testid='button-text'] {
        display: block;
      }

      > button[data-component='series-ctas-save-trigger'] {
        width: 126px;
      }

      > div[id='popover-wrapper'] {
        width: 126px;
      }

      > div[id='popover-wrapper']
        > div[id='popover-trigger']
        > button[data-component='series-ctas-save-trigger'] {
        width: 100%;
      }
    `,"group2")};
`,S=u.default.span.withConfig({displayName:"SeriesCtas.styles__SeriesPrimaryCtaLoadingStateStyled",componentId:"sc-bca9824d-3"})`
  ${({theme:e})=>u.css`
    width: 248px;
    height: 44px;
    display: flex;
    align-items: center;
    justify-content: center;
    background-color: ${e.container.onInverseBG3.value};
    color: ${e.interactiveInnner.onInverseBG.value};
    cursor: not-allowed;

    ${(0,g.applyStylesForBreakpoints)(u.css`
        width: 203px;
      `,"group3")};

    ${(0,g.applyStylesForBreakpoints)(u.css`
        width: unset;
      `,"group2")};
  `};
`,$=u.default.button.withConfig({displayName:"SeriesCtas.styles__SeriesSubscribeButtonStyled",componentId:"sc-bca9824d-4"})`
  ${({theme:e})=>u.css`
    background-color: ${e.subscription.button.default.normal.background.value};
    color: ${e.subscription.button.default.normal.content.value};
    cursor: pointer;
    border: 2px solid ${e.subscription.button.default.normal.background.value};
    ${(0,f.applyTypography)(e.button.regular)};
    width: 248px;
    display: flex;
    line-height: 28px;
    padding: 6px 36px;

    svg {
      width: 14px;
      height: 28px;
      margin-right: 8px;
    }
    ${(0,g.applyStylesForBreakpoints)(u.css`
        width: 203px;
        padding: 6px 16px;
      `,"group3")};
    ${(0,g.applyStylesForBreakpoints)(u.css`
        width: 100%;
        padding: 6px 24px;
        justify-content: center;
      `,"group2")};

    &:hover,
    &:focus {
      background-color: ${e.subscription.button.hover.normal.background.value};
      border: 2px solid ${e.subscription.button.hover.normal.background.value};
      outline: 2px solid ${e.subscription.button.hover.normal.background.value};
    }

    &:focus {
      outline: none;
      position: relative;
      border: 2px solid ${e.subscription.button.default.normal.content.value};

      &::before {
        content: '';
        inset: -3.5px;
        border: 2px solid ${e.subscription.button.focused.normal.stroke.value};
        position: absolute;
      }
    }
  `};
`;e.s(["SeriesCtasButtonStyled",0,x,"SeriesCtasExtraActionsStyled",0,w,"SeriesCtasStyled",0,b,"SeriesPrimaryCtaLoadingStateStyled",0,S,"SeriesSubscribeButtonStyled",0,$],818883);let C=({title:e,episodes:a=[]})=>{let{length:s}=a,[o]=a,{path:l}=o??{};return(0,t.jsxs)(b,{children:[(0,t.jsx)(i.default,{condition:!!s,wrapper:e=>(0,t.jsx)(n.default,{href:l,children:e}),children:(0,t.jsx)(x,{isInverse:!0,type:"general",size:"medium",text:"Watch now",disabled:!s,tabIndex:-1})}),(0,t.jsx)(x,{isInverse:!0,type:"ghost",size:"medium",text:"Watch trailer"}),(0,t.jsxs)(w,{children:[(0,t.jsx)(r,{action:"save",variant:"audio",isInverse:!0}),(0,t.jsx)(v,{variant:"video-series-page",title:e,avProperties:{},contentTopic:""})]})]})};var j=e.i(548241);let P=()=>(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(m.default,{disabled:!0,type:"unboxed-share",icon:"social:share",size:"small",text:"Share",iconPosition:"right"}),(0,t.jsx)(r,{action:"save",variant:"news",text:"Save",iconPosition:"right",size:"small"})]});var A=e.i(65739),k=e.i(202680),T=e.i(296601),B=e.i(48397);let I=()=>(0,t.jsxs)(T.PaginationStyled,{children:[(0,t.jsx)(B.PaginationButtonStyled,{$isDisabled:!0,$isInverse:!1,$isActive:!1,children:(0,t.jsx)(A.default,{name:"arrows:chevron-left",width:15})}),(0,t.jsx)(k.PaginationPlaceholder,{isInverse:!1}),(0,t.jsx)(B.PaginationButtonStyled,{$isDisabled:!0,$isInverse:!1,$isActive:!1,children:(0,t.jsx)(A.default,{name:"arrows:chevron-right",width:15})})]}),_=(0,a.default)(()=>e.A(176096),{loadableGenerated:{modules:[964284]},ssr:!1}),D=(0,a.default)(()=>e.A(684958),{loadableGenerated:{modules:[208405]},ssr:!1,loading:()=>(0,t.jsx)(P,{})}),F=(0,a.default)(()=>e.A(646790),{loadableGenerated:{modules:[621743]},ssr:!1}),G=(0,a.default)(()=>e.A(704815),{loadableGenerated:{modules:[340986]}}),N=(0,a.default)(()=>e.A(98934),{loadableGenerated:{modules:[700930]},ssr:!1}),E=(0,a.default)(()=>e.A(762970),{loadableGenerated:{modules:[343854]}}),L=(0,a.default)(()=>e.A(593201),{loadableGenerated:{modules:[846310]},ssr:!1}),M=(0,a.default)(()=>e.A(211169),{loadableGenerated:{modules:[230230]},ssr:!1}),U=(0,a.default)(()=>e.A(445290),{loadableGenerated:{modules:[924189]},ssr:!1}),R=(0,a.default)(()=>e.A(871926),{loadableGenerated:{modules:[995919]},ssr:!1}),z=(0,a.default)(()=>e.A(439890),{loadableGenerated:{modules:[511310]},ssr:!1,loading:()=>(0,t.jsx)(I,{})}),O=(0,a.default)(()=>e.A(922605),{loadableGenerated:{modules:[748558]},ssr:!1}),V=(0,a.default)(()=>e.A(260421),{loadableGenerated:{modules:[47375]},ssr:!1}),H=(0,a.default)(()=>e.A(967106),{loadableGenerated:{modules:[766583]},ssr:!1}),K=(0,s.withNextDynamic)(s=>(0,a.default)(()=>e.A(272637),{loadableGenerated:{modules:[329301]},ssr:!1,loading:()=>(0,t.jsx)(r,{...s()})})),W=(0,a.default)(()=>e.A(717929),{loadableGenerated:{modules:[701066]},ssr:!1}),J=(0,a.default)(()=>e.A(739128),{loadableGenerated:{modules:[91973]}}),Q=(0,s.withNextDynamic)(s=>(0,a.default)(()=>e.A(611005),{loadableGenerated:{modules:[549362]},ssr:!1,loading:()=>(0,t.jsx)(C,{...s()})})),q=(0,s.withNextDynamic)(s=>(0,a.default)(()=>e.A(506839),{loadableGenerated:{modules:[713866]},ssr:!1,loading:()=>(0,t.jsx)(j.default,{...s(),isSubscriptionAllowed:!0})}));e.s(["AccountButtons",0,_,"ArticlePageButtons",0,D,"Dropdown",0,G,"Embed",0,N,"FeedbackForm",0,E,"Include",0,L,"IndexCardLinks",0,M,"MediaProgress",0,F,"NonPlayableSection",0,U,"Obituary",0,R,"Pagination",0,z,"PlayableStandalone",0,O,"PlayableWorldNews",0,V,"RemoveButton",0,H,"SaveButton",0,K,"SavedItemsPage",0,W,"SeriesCtas",0,Q,"SeriesTabs",0,q,"Slideshow",0,J],459949)}]);