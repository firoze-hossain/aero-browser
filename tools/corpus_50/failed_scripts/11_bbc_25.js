// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0vumwliu808a5.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0vumwliu808a5.js:98: SyntaxError (98:3560): unterminated template literal
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,117191,e=>{"use strict";var t=e.i(391398),a=e.i(191788),l=e.i(868783),o=e.i(895270),i=e.i(704570),n=e.i(147097),s=e.i(760814),r=e.i(339228);let d=s.css`
  .dotcom-ad {
    max-width: 100%;
    overflow-x: hidden;
  }
`,c=e=>s.css`
  ${({theme:t})=>s.css`
    .dotcom-ad.active {
      padding-top: 15px;
      padding-bottom: 5px;

      ${e?s.css`
            background-color: ${t.advert.onInverse.container.value} !important;
            border-top: 1px solid ${t.advert.onInverse.border.value} !important;
            border-bottom: 1px solid ${t.advert.onInverse.border.value} !important;
          `:s.css`
            border-top: 1px solid ${t.advert.border.value} !important;
            border-bottom: 1px solid ${t.advert.border.value} !important;
          `};
    }
  `};
`,u=s.default.div.withConfig({displayName:"AdSlot.styles__AdSlotContainerStyled",componentId:"sc-4b576bed-0"})`
  ${({theme:e,$isDark:t,$type:a,$hasPlaceholder:l})=>{let o,i;return s.css`
    ${d}

    ${l&&(o="mid"===a||a?.startsWith("mid_"),i="sid"===a||a?.startsWith("sid_"),s.css`
        background-color: ${e.advert.container.value};

        ${i&&s.css`
          max-height: 655px;
        `}

        ${o&&s.css`
          /* - Ad: 250px
           * - dotcom-ad-text-wrapper (25px with -12px margin-top): +13px
           * - dotcom-ad-inner margin-bottom: +8px
           * - Container padding + borders (15px + 5px + 1px + 1px): +22px
           */
          height: 293px;

          ${(0,r.applyStylesForBreakpoints)(s.css`
              height: 293px;
            `,"group4")}

          ${(0,r.applyStylesForBreakpoints)(s.css`
              height: 293px;
            `,"group2")}
        `}

        ${!o&&!i&&s.css`
          height: 278px;

          ${(0,r.applyStylesForBreakpoints)(s.css`
              height: 118px;
            `,"group4")}

          ${(0,r.applyStylesForBreakpoints)(s.css`
              height: 78px;
            `,"group2")}
        `}
      `)};

    ${(()=>{switch(a){case"spo":case"col":return s.css``;case"mid":return s.css`
            ${c(t)};

            ${t?s.css`
                  padding-block: 24px;

                  ${(0,r.applyStylesForBreakpoints)(s.css`
                      padding-block: 16px;
                    `,"group2")}
                `:s.css`
                  margin-block: 48px;

                  ${(0,r.applyStylesForBreakpoints)(s.css`
                      margin-block: 32px;
                    `,"group2")}
                `};
          `;default:return s.css`
            ${c(t)};
          `}})()};
  `}};
`,p=s.default.div.withConfig({displayName:"AdSlot.styles__AdSlotDummyContainerStyled",componentId:"sc-4b576bed-1"})`
  display: contents;

  ${d}
`;function g(e){let[t]=e.split("_");return t}let f=({type:e,sponsorAdTargetingValues:l=null,isFullWidth:s=!0,onAdvertRendered:r,deferRequest:d=!1,forwardedAdRef:c={current:null},showPlaceholder:f=!1,showContainer:S=!0})=>{let{allowAdvertising:m=!0}=(0,i.usePageData)(),h=(0,n.getIsClient)(),y=(0,a.useRef)(null),T=(0,a.useRef)(null),I=(0,o.useDarkMode)(),[_,v]=(0,a.useState)(e),[$,b]=(0,a.useState)(f||e.includes("sid_")),x=()=>{let e=new IntersectionObserver(([t])=>{!t.isIntersecting&&(b(!1),T.current&&e.unobserve(T.current))},{root:null,rootMargin:"0px",threshold:0});T.current&&e.observe(T.current)},A=()=>{if(!m)return;let{coll_name:e}=l||{};h&&"col"===_&&(window._ads=window._ads||{colSlots:{},colSlotCount:0},window._ads.colSlots[e]?v(`col_${window._ads.colSlots[e]}`):(window._ads.colSlotCount++,window._ads.colSlots[e]=window._ads.colSlotCount,v(`col_${window._ads.colSlotCount}`))),window.dotcom.cmd.push(()=>{l?window.dotcom.ads.registerSlot(_,l):window.dotcom.ads.registerSlot(_),(r||f)&&window.googletag.cmd.push(()=>{window.googletag.pubads().addEventListener("slotRenderEnded",e=>{let{slot:t,isEmpty:a,size:l}=e;if(t.getSlotElementId().replace("dotcom-slot-","")===_){let[,e]=l??[0,0];r?.(e),a?x():b(!1)}})})})},w=()=>{$&&x()};return((0,a.useImperativeHandle)(c,()=>({requestAd:A,closePlaceholder:w})),(0,a.useEffect)(()=>{if(!m||d)return;A();let e=y.current;return()=>{e&&window.dotcom.cmd.push(()=>{window.dotcom.ads.destroySlot(_)})}},[_,m,d]),m)?(0,t.jsx)(S?u:p,{ref:T,"data-testid":"ad-unit","data-component":"ad-slot",$type:g(e),$isFullWidth:s,$isDark:I,$hasPlaceholder:$,children:(0,t.jsx)("div",{ref:y,"data-testid":`dotcom-${_}`,id:`dotcom-${_}`,className:"dotcom-ad"})}):null};f.displayName="AdSlot";let S=(0,l.withCMSFallback)(f,({type:e,isFullWidth:a=!0})=>(0,t.jsx)(u,{$type:g(e),$isFullWidth:a,$isDark:!1,$hasPlaceholder:!1,"data-component":"ad-slot","data-testid":"ad-unit",children:(0,t.jsx)("div",{"data-testid":`dotcom-${e}`,id:`dotcom-${e}`,className:"dotcom-ad"})}));e.s(["AdSlot",0,f,"default",0,S],117191)},692935,e=>{"use strict";var t=e.i(102705),a=e.i(740889),l=e.i(670257),o=e.i(46315);e.s(["default",0,function(e,i){return((0,o.default)(e)?t.default:l.default)(e,(0,a.default)(i,3))}])},298915,898388,e=>{"use strict";var t=e.i(879677),a=e.i(692935),l=e.i(57988),o=e.i(240911);let i=(0,a.default)(Array(6),()=>"0 16px"),n=(0,a.default)(Array(6),()=>"16px"),s={1:2,2:2,3:[2,3,3,3],5:[2,3,5,5]},r=[2,3,4,4];e.s(["columnAmountLookupTable",0,s,"defaultColumnAmount",0,r,"gridGap",0,n,"margin",0,i],898388),e.s(["getColumnsAmount",0,(e,l)=>{if(l){let t=e>5?3:2;return[1,1,"repeat(2, 1fr) min-content","repeat(2, 1fr) min-content",`repeat(${t}, 1fr) min-content`,`repeat(${t}, 1fr) min-content`]}{let l=(0,t.default)(s[e],r);return[1,1,...Array.isArray(l)?l:(0,a.default)([,,,,],()=>l)]}},"getNevadaCardKey",0,(e,t)=>`${e.id??e.href??e.title??"card"}-${t}`,"getRowsAmount",0,(e,t)=>{if(!t)return(0,a.default)(Array(6),()=>"auto");{let t=e>5?3:2;return["auto","auto",Math.ceil(e/2),Math.ceil(e/2),Math.ceil(e/t),Math.ceil(e/t)]}},"useIsHomePageRecommendedSection",0,e=>{let[t]=(0,l.useCurrentSlug)();return t===o.BASE_SLUG&&"Recommended"===e}],298915)},303764,e=>{"use strict";var t=e.i(391398),a=e.i(117191),l=e.i(65739),o=e.i(893409);let i=({children:e,href:a,analytics:l})=>a?(0,t.jsx)(o.default,{href:a,analytics:l,children:e}):(0,t.jsx)("div",{children:e});var n=e.i(760814),s=e.i(339228),r=e.i(570549);let d=n.default.hr.withConfig({displayName:"SectionTitle.styles__HorizontalLineStyled",componentId:"sc-2dfed50c-0"})`
  ${({theme:e,$isInverse:t,$withMargin:a,$isFullWidth:l})=>n.css`
    margin: ${l?"0":"0 16px"};
    border-width: 0;
    height: 2px;
    width: 100%;
    background-color: ${e.divider[t?"lowEmphasis":"highEmphasis"].value};

    ${l&&n.css`
      display: block !important;
    `}

    ${a&&n.css`
      margin-bottom: 24px;
    `}
  `}
`,c=n.default.div.withConfig({displayName:"SectionTitle.styles__HorizontalWithChevronsStyled",componentId:"sc-2dfed50c-1"})`
  display: flex;
  flex-direction: row;
  justify-content: space-between;
  align-items: center;
`,u=n.default.div.withConfig({displayName:"SectionTitle.styles__SectionTitleContainerStyled",componentId:"sc-2dfed50c-2"})`
  ${({$isSponsored:e,$withMarginBottom:t=!0})=>n.css`
    ${t&&n.css`
      margin-bottom: 24px;
    `};

    ${e&&n.css`
      padding-right: 16px;
      margin-bottom: 12px;
    `}

    ${t&&(0,s.applyStylesForBreakpoints)(n.css`
        margin-bottom: 16px;
      `,"group2")}
  `}
`,p=n.default.div.withConfig({displayName:"SectionTitle.styles__SectionTitleWrapperStyled",componentId:"sc-2dfed50c-3"})`
  ${({theme:e,$isFullWidth:t,$isInverse:a,$isSponsored:l,$justifyContent:o="space-between"})=>n.css`
    padding: ${t?"0":"0 16px"};
    color: ${a?e.text.onInverseBG.default.value:e.text.default.value};
    display: flex;
    align-items: start;
    justify-content: ${o};
    margin-top: 8px;

    ${l&&n.css`
      padding-right: 112px;
    `}

    ${(0,s.applyStylesForBreakpoints)(n.css`
        ${l&&n.css`
          transform: none;
        `}
      `,"group2")}
  `}
`,g=n.default.h3.withConfig({displayName:"SectionTitle.styles__SectionTitleStyled",componentId:"sc-2dfed50c-4"})`
  ${({theme:e,$isInverse:t,$variant:a,$shouldUnderline:l})=>n.css`
    svg {
      display: inline-block;
      vertical-align: ${"promoHeadline"===a?"middle":"text-top"};
      width: 20px;
      fill: ${t?e.interactive4.onInverseBG.default.value:e.interactive4.onDefaultBG.default.value};

      ${(0,s.applyStylesForBreakpoints)(n.css`
          width: 18px;
        `,"group2")}
    }

    color: ${t?e.text.onInverseBG.default.value:e.text.default.value};

    ${l&&n.css`
      &:hover {
        text-decoration: underline;
      }
    `}

    ${"promoHeadline"===a&&n.css`
      ${(0,r.applyTypography)(e.promoHeadline.veryLarge.default.bpLarge)};
    `}

    ${"default"===a&&n.css`
      ${(0,r.applyTypography)(e.sectionTitle.bpLarge)};
    `}

    ${(0,s.applyStylesForBreakpoints)(n.css`
        ${"promoHeadline"===a&&n.css`
          ${(0,r.applyTypography)(e.promoHeadline.veryLarge.default.bpSmall)};
        `}

        ${"default"===a&&n.css`
          ${(0,r.applyTypography)(e.sectionTitle.bpSmall)};
        `}
      `,"group2","group1")}
  `};
`,f=n.default.div.withConfig({displayName:"SectionTitle.styles__SectionSponsorStyled",componentId:"sc-2dfed50c-5"})`
  display: flex;
  justify-content: flex-end;
  margin: auto;

  ${(0,s.applyStylesForBreakpoints)(n.css`
      margin-top: 8px;
    `,"group2")}
`;e.s(["default",0,e=>{let{title:o,hasControlButtons:n=!1,testId:s,isInverse:r,titleAsHeadingTag:S=!0,isFullWidth:m=!1,href:h,variant:y,hrOverride:T,controlButtonsPortalRef:I,analytics:_,isSponsored:v,hasSponsorAdSlot:$=!1,sponsorAdTargetingValues:b=null,withMarginBottom:x}=e,A=!!o||n,w=T??A;return(0,t.jsxs)(u,{$isSponsored:v,$withMarginBottom:x,children:[(0,t.jsx)(c,{...v?{ref:I}:{},children:w&&(0,t.jsx)(d,{$isSponsored:v,"data-testid":s&&s+"-line",$isInverse:r,$withMargin:!A,$isFullWidth:m})}),A&&(0,t.jsx)(p,{...!v?{ref:I}:{},...!o?{$justifyContent:"flex-end"}:{},$isSponsored:v,$isFullWidth:m,"data-testid":"section-title-wrapper",$href:h,children:o&&(0,t.jsx)(i,{href:h,analytics:_,children:(0,t.jsxs)(g,{$variant:y,as:S?"h2":"span","data-testid":s&&s+"-title",$isInverse:r,$shouldUnderline:!!h,children:[o,h&&(0,t.jsx)(l.default,{testId:"section-title-chevron",name:"arrows:chevron-right"})]})})}),v&&$&&(0,t.jsx)(f,{children:(0,t.jsx)(a.default,{type:"col",sponsorAdTargetingValues:b,isFullWidth:!1})})]})}],303764)},705832,e=>{"use strict";var t=e.i(760814),a=e.i(339228),l=e.i(570549);t.default.h2.withConfig({displayName:"Section.styles__SectionTitle",componentId:"sc-934b69c3-0"})`
  ${({theme:e})=>t.css`
    margin-top: 8px;
    margin-left: 16px;
    margin-bottom: 24px;
    ${(0,l.applyTypography)(e.sectionTitle.bpLarge)};
    color: ${e.text.default.value};
    ${(0,a.applyStylesForBreakpoints)(t.css`
        margin-bottom: 16px;
      `,"group1","group2")}
    ${(0,a.applyStylesForBreakpoints)(t.css`
        ${(0,l.applyTypography)(e.sectionTitle.bpSmall)};
      `,"group1")}
  `}
`;let o=t.default.section.withConfig({displayName:"Section.styles__SectionOuterStyled",componentId:"sc-934b69c3-1"})`
  ${({theme:e,$isInverse:l,$withPadding:o,$withMargin:i,$hasLastSectionMargin:n=!0,$isNonPlayable:s,$showSeparatorWhenFirst:r})=>t.css`
    display: grid;
    width: 100%;
    background-color: ${l?e.container.onInverseBG2.value:e.container.onDefaultBG4.value};

    ${o&&t.css`
      padding-block: 24px;

      ${(0,a.applyStylesForBreakpoints)(t.css`
          padding-block: 16px;
        `,"group2")};
    `}

    ${i&&t.css`
      margin-block: 48px;

      &:first-of-type {
        margin-top: 0;
      }

      ${(0,a.applyStylesForBreakpoints)(t.css`
          margin-block: 32px;

          &:first-of-type {
            margin-top: 0;
          }
        `,"group2")};
    `}

    ${n&&t.css`
      &:last-of-type {
        margin-bottom: 120px;
      }
    `};

    ${!r&&!s&&t.css`
      &:first-of-type hr {
        display: none;
      }
    `};
  `}
`,i=t.default.div.withConfig({displayName:"Section.styles__SectionStyled",componentId:"sc-934b69c3-2"})`
  ${({$withPaddingBottom:e,$minWidthZero:l})=>t.css`
    max-width: 1280px;
    width: 100%;
    position: relative;

    ${l&&t.css`
      min-width: 0;
    `}

    ${e&&t.css`
      padding-bottom: 48px;
    `}

    ${(0,a.applyStylesForBreakpoints)(t.css`
        margin: 0 auto;
      `,"group6")}
  `};
`,n=t.default.div.withConfig({displayName:"Section.styles__SectionChevronContainerStyled",componentId:"sc-934b69c3-3"})`
  ${({theme:e,$isInverse:l,$isSponsored:o})=>t.css`
    padding: 14px 0;
    margin-left: auto;

    ${(0,a.applyStylesForBreakpoints)(t.css`
        padding: 0;
      `,"group2")}

    ${o&&t.css`
      position: absolute;
      top: -11px;
      right: 0;
      padding: 0;
      background-color: ${l?e.container.onInverseBG2.value:e.container.onDefaultBG4.value};

      ${(0,a.applyStylesForBreakpoints)(t.css`
          top: -15px;
          padding: 0;
        `,"group2")}
    `}
  `}
`;e.s(["SectionChevronContainerStyled",0,n,"SectionOuterStyled",0,o,"SectionStyled",0,i])},812345,e=>{"use strict";var t=e.i(168489);let a=(0,t.default)(()=>e.A(650607),{loadableGenerated:{modules:[986513]}}),l=(0,t.default)(()=>e.A(48593),{loadableGenerated:{modules:[418214]}}),o=(0,t.default)(()=>e.A(370277),{loadableGenerated:{modules:[858488]}}),i=(0,t.default)(()=>e.A(90278),{loadableGenerated:{modules:[941820]}}),n=(0,t.default)(()=>e.A(10662),{loadableGenerated:{modules:[126133]}}),s=(0,t.default)(()=>e.A(242924),{loadableGenerated:{modules:[789046]}}),r=(0,t.default)(()=>e.A(413120),{loadableGenerated:{modules:[629472]}}),d=(0,t.default)(()=>e.A(252838),{loadableGenerated:{modules:[826615]}}),c=(0,t.default)(()=>e.A(788686),{loadableGenerated:{modules:[759759]}}),u=(0,t.default)(()=>e.A(87758),{loadableGenerated:{modules:[624948]}}),p=(0,t.default)(()=>e.A(786799),{loadableGenerated:{modules:[978156]}}),g=(0,t.default)(()=>e.A(784525),{loadableGenerated:{modules:[848913]}}),f=(0,t.default)(()=>e.A(277576),{loadableGenerated:{modules:[793012]}}),S=(0,t.default)(()=>e.A(768052),{loadableGenerated:{modules:[313037]}}),m=(0,t.default)(()=>e.A(300810),{loadableGenerated:{modules:[448768]}}),h=(0,t.default)(()=>e.A(250904),{loadableGenerated:{modules:[781027]}}),y=(0,t.default)(()=>e.A(886105),{loadableGenerated:{modules:[630410]}}),T=(0,t.default)(()=>e.A(995184),{loadableGenerated:{modules:[913839]}}),I=(0,t.default)(()=>e.A(373788),{loadableGenerated:{modules:[948275]}}),_=(0,t.default)(()=>e.A(837652),{loadableGenerated:{modules:[320925]}}),v=(0,t.default)(()=>e.A(747401),{loadableGenerated:{modules:[843760]}}),$=(0,t.default)(()=>e.A(918987),{loadableGenerated:{modules:[419297]}}),b=(0,t.default)(()=>e.A(338140),{loadableGenerated:{modules:[70045]}}),x=(0,t.default)(()=>e.A(834577),{loadableGenerated:{modules:[79980]}}),A=(0,t.default)(()=>e.A(649857),{loadableGenerated:{modules:[402966]}}),w=(0,t.default)(()=>e.A(758068),{loadableGenerated:{modules:[963698]}}),C=(0,t.default)(()=>e.A(273528),{loadableGenerated:{modules:[302001]}}),N=(0,t.default)(()=>e.A(554740),{loadableGenerated:{modules:[859411]}}),k=(0,t.default)(()=>e.A(884690),{loadableGenerated:{modules:[689304]}}),O=(0,t.default)(()=>e.A(64898),{loadableGenerated:{modules:[948269]}}),E=(0,t.default)(()=>e.A(395731),{loadableGenerated:{modules:[577968]}}),G=(0,t.default)(()=>e.A(63325),{loadableGenerated:{modules:[299169]}}),R=(0,t.default)(()=>e.A(813116),{loadableGenerated:{modules:[419303]}}),B=(0,t.default)(()=>e.A(756465),{loadableGenerated:{modules:[990734]}}),H=(0,t.default)(()=>e.A(778933),{loadableGenerated:{modules:[830740]}}),W=(0,t.default)(()=>e.A(33632),{loadableGenerated:{modules:[462292]}}),L=(0,t.default)(()=>e.A(332619),{loadableGenerated:{modules:[142080]}}),F=(0,t.default)(()=>e.A(155649),{loadableGenerated:{modules:[925278]}}),j=(0,t.default)(()=>e.A(220252),{loadableGenerated:{modules:[81272]}});e.s(["COLLECTION_DICTIONARY",0,{alaska:a,alberta:l,california:o,connecticut:i,delaware:n,florida:s,georgia:r,guam:d,hawaii:c,idaho:u,illinois:p,indiana:g,iowa:f,kansas:S,kentucky:m,maine:h,massachusetts:y,montana:T,nebraska:I,nevada:_,newjersey:v,newyork:$,northcarolina:b,northdakota:x,ohio:A,oregon:w,pennsylvania:C,puertorico:N,quebec:E,southcarolina:k,southdakota:O,tennessee:G,texas:R,vermont:B,videosOfTheDay:()=>null,virginia:H,washington:W,westvirginia:L,wisconsin:F,wyoming:j},"DARK_BY_DEFAULT_SECTIONS",0,["alberta","texas","hawaii","kentucky"],"SECTIONS_SHOWING_SEPARATOR_WHEN_FIRST",0,["alaska","ohio","texas","vermont","wisconsin"],"SECTIONS_SHOWING_TITLE_WHEN_FIRST",0,["alberta","hawaii"],"SECTIONS_WITHOUT_LAST_SECTION_MARGIN",0,["kentucky","alabama"],"SECTIONS_WITHOUT_OUTER_MARGIN",0,["alabama"],"SECTIONS_WITH_AUDIO_PAGE_TYPE",0,["idaho"],"SECTIONS_WITH_CUSTOM_TITLE_RULE",0,["kentucky"],"SECTIONS_WITH_INSET_PADDING",0,["texas","hawaii"],"SECTIONS_WITH_LAYOUT",0,["alaska","alberta","california","connecticut","maine","montana","oregon","puertorico","virginia","vermont","washington"],"SECTIONS_WITH_LAYOUT_BACKGROUND",0,["alaska"],"SECTIONS_WITH_LENGTH",0,["connecticut","florida","georgia","illinois","nevada","newyork","ohio","virginia"],"SECTIONS_WITH_OWN_ANALYTICS_DATASET",0,["wyoming"],"SECTIONS_WITH_PROMO_TITLE",0,["wyoming"],"SECTIONS_WITH_SPONSOR_AD_SLOT",0,["texas"]])},445793,e=>{"use strict";var t=e.i(865029);e.s(["useAnalyticsGroupProperties",0,function({audioPageType:e,sectionNumber:a=0,content:l,innerCollections:o,link:i,paginationData:n,title:s,type:r,analyticsGroupNameOverride:d}){let c=e&&n?n.total:l.length||(o?.length?o?.map(e=>e.data).flat().length:0),u={group_type:`${r}-${c}`,group_position:a+1,group_item_count:c,...s?{group_name:s}:{},...i?{group_link:i}:{}};return d&&(u.group_name=d),{dataset:(0,t.getAnalyticsGroupDataset)(u),sectionTitleAnalytics:{eventGrouping:"section_title_select",eventProperties:{},groupProperties:u}}}],445793)},885082,e=>{"use strict";var t=e.i(191788);e.s(["useCallbackRef",0,function(){let[e,a]=(0,t.useState)(null);return[(0,t.useMemo)(()=>({current:e}),[e]),(0,t.useCallback)(e=>a(e),[])]}],885082)},494726,828620,e=>{"use strict";let t=["alberta","delaware","iowa","kentucky","louisiana","maryland","michigan","minnesota","newmexico","texas"];e.s(["SECTIONS_WITH_CHEVRONS",0,t],828620);var a=e.i(812345);let l=e=>e?e.replace(/ /g,"-").replace(/["';^=()!<>+[\]#,*&~]/g,"").toLowerCase():"";function o(e,t){return t.includes(e)}function i(e){let{type:a}=e;return t.includes(a)}e.s(["getDisplayedSectionTitle",0,function(e,t,l){return!l||o(e,a.SECTIONS_SHOWING_TITLE_WHEN_FIRST)?t:""},"getHasControlButtons",0,i,"getIsPromoSection",0,function(e){let{type:t}=e;return o(t,["oregon","montana","california"])},"getIsSectionInverse",0,function(e){let{style:t,isInverse:l,type:i}=e,n=o(i,a.DARK_BY_DEFAULT_SECTIONS);return"dark"===t||l||n},"getShowSectionTitle",0,function(e){let{type:t,title:l}=e,o="string"==typeof l&&l.length>0,n=i(e);return!a.SECTIONS_WITH_CUSTOM_TITLE_RULE.includes(t)&&o||n},"getSponsorAdTargetingValues",0,({inverse:e,type:t,sectionTitle:a,content:o})=>{if("texas"!==t&&"montana"!==t&&"california"!==t&&"quebec"!==t)return null;let i=l(o[0]?.title),n=l(a);return{col:"montana"===t||"california"===t||"quebec"===t?i:"texas"===t?n||i:"",coll_scheme:e?"dark":"light",coll_type:e?`${t}-dark`:t,coll_name:n||i}},"isSectionTypeIncluded",0,o,"isValidSectionType",0,function(e){return e in a.COLLECTION_DICTIONARY}],494726)},69286,828564,e=>{"use strict";var t=e.i(391398),a=e.i(191788),l=e.i(298915),o=e.i(519894),i=e.i(812345);let n=(0,a.createContext)(i.COLLECTION_DICTIONARY),{Provider:s}=n,r=()=>(0,a.useContext)(n);e.s(["default",0,r,"useIsSectionEnabled",0,function(e,t=""){let a=(0,o.useFeatureFlag)("vertical-video-rail"),i=(0,o.useFeatureFlag)("piano-homepage-nevada"),n=(0,l.useIsHomePageRecommendedSection)(t);switch(e){case"alberta":return a;case"nevada":if(n&&!i)return!1;return!0;default:return!0}}],69286);var d=e.i(445793),c=e.i(828620),u=e.i(494726);e.s(["default",0,e=>{let{type:a,title:l,summary:o,sectionTitleProps:n,content:s=[],innerCollections:p=[],collectionId:g,paginationData:f,adBlock:S,sectionNumber:m=0,isSponsored:h=!1,isAutoPlayDisabled:y,playlistMode:T,audioPageType:I="",cta:_,analyticsGroupNameOverride:v,scrollContainerRef:$,scrollableContentRef:b,controlButtonsPortalRef:x}=e,A=r()[a],w=(0,u.getIsSectionInverse)(e),C=n?.link??"",N=(0,u.isSectionTypeIncluded)(a,i.SECTIONS_WITH_OWN_ANALYTICS_DATASET),k=(0,u.isSectionTypeIncluded)(a,i.SECTIONS_WITH_AUDIO_PAGE_TYPE),O=c.SECTIONS_WITH_CHEVRONS.includes(a),{dataset:E}=(0,d.useAnalyticsGroupProperties)({audioPageType:I,sectionNumber:m,content:s,innerCollections:p,link:C,paginationData:f,sectionTitleProps:n,title:l,type:a,analyticsGroupNameOverride:v}),G=(0,u.getSponsorAdTargetingValues)({inverse:w,type:a,sectionTitle:l||"",content:s});return A?(0,t.jsx)(A,{collectionAnalytics:a,scrollableContentRef:b,scrollContainerRef:$,paginationData:f,collectionId:g,content:s,innerCollections:p,isInverse:w,adBlock:S,title:l,summary:o,type:a,isSponsored:h,isAutoPlayDisabled:y,dataset:N?E:{},href:C,playlistMode:T,cta:_,...O&&!h&&{controlButtonsPortalRef:x},...k&&{audioPageType:I},...G&&{sponsorAdTargetingValues:G}}):null}],828564)},866417,44115,e=>{"use strict";var t=e.i(191788),a=e.i(996847),l=e.i(879677),o=e.i(249356),i=e.i(468364);function n(e){if(!e)return{isLeftScrollAvailable:!1,isRightScrollAvailable:!1};{let{scrollWidth:t,scrollLeft:a,offsetWidth:l}=e;return{isLeftScrollAvailable:a>0,isRightScrollAvailable:Math.floor(t)-Math.ceil(a+l)>0}}}e.s(["useScrollSnap",0,function(e,s=!0){let[r,d]=(0,t.useState)({isLeftScrollAvailable:!1,isRightScrollAvailable:!1}),c=(0,a.default)(()=>{let{current:t}=e;if(t){let e=n(t);(0,o.default)(r,e)||d(e)}},100,{leading:!1,trailing:!0});return(0,i.useResizeObserver)(e,e=>{let[t]=e,{target:a}=t;if(a){let e=n(a);(0,o.default)(r,e)||d(e)}},100),(0,t.useEffect)(()=>{let{current:t}=e;t&&d(n(t))},[e]),(0,t.useEffect)(()=>{let{current:t}=e;return t?.addEventListener("scroll",c),()=>{t?.removeEventListener("scroll",c)}},[e,c]),{scrollStatus:r,onArrowClick:t=>{let{current:a}=e;if(a){let{scrollLeft:e}=a,o="left"===t?-1:1,{width:i}=a.getBoundingClientRect();if(s){let t=(e=>{let t=Array.from(e.children)[0];if(t&&"contents"===window.getComputedStyle(t).display){let e=Array.from(t.children);e.length>0&&(t=e[0])}return t})(a),{width:n}=(0,l.default)(t?.getBoundingClientRect(),{width:0}),s=parseInt(window.getComputedStyle(a).columnGap)||0,{scrollWidth:r,offsetWidth:d}=a,c=Math.min(Math.max(e+o*Math.floor(i/n)*(n+s),0),r-d);a.scrollTo({left:c,behavior:"smooth"})}else{let l=Array.from(a.children),n=e+("right"===t?i:0),s=l.reduce((e,t)=>{let{width:a}=t.getBoundingClientRect(),{offsetLeft:l}=t,o=n-a-l;return o>0?o:e},0),{scrollWidth:r,offsetWidth:d}=a,c=Math.min(Math.max(e+o*(i-s),0),r-d);a.scrollTo({left:c,behavior:"smooth"})}}}}}],866417);var s=e.i(391398),r=e.i(65739),d=e.i(760814),c=e.i(339228);let u=d.default.div.withConfig({displayName:"SectionTitleChevrons.styles__SectionTitleButtonsStyled",componentId:"sc-460c7da3-0"})`
  ${({theme:e,$isSponsored:t,$variant:a,$isInverse:l})=>d.css`
    color: ${l?e.interactive4.onInverseBG.default.value:e.interactiveInnner.onDefaultBG.value};
    display: flex;
    height: auto;
    column-gap: 12px;
    margin-left: auto;

    ${(()=>{switch(a){case"texas":return d.css`
            padding: 0 12px 0 0;

            ${t&&d.css`
              padding-left: 12px;
            `}

            ${(0,c.applyStylesForBreakpoints)(d.css`
                padding: 0 0 0 10px;

                ${t&&d.css`
                  padding-left: 12px;
                `}
              `,"group2")}
          `;case"louisiana":return d.css`
            justify-content: flex-end;
            column-gap: 4px;
          `;case"delaware":case"iowa":case"kentucky":case"minnesota":return d.css`
            margin-right: 0;
            width: 72px;

            ${(0,c.applyStylesForBreakpoints)(d.css`
                display: none;
              `,"group2")}
          `;case"maryland":case"michigan":case"newmexico":return d.css`
            width: 60px;

            ${(0,c.applyStylesForBreakpoints)(d.css`
                width: 76px;
              `,"group2")}
          `}})()};
  `}
`,p=d.default.button.withConfig({displayName:"SectionTitleChevrons.styles__SectionTitleButtonStyled",componentId:"sc-460c7da3-1"})`
  ${({theme:e,$variant:t,disabled:a})=>d.css`
    display: flex;
    height: 24px;
    width: 24px;
    justify-content: center;
    align-items: center;
    cursor: pointer;

    ${(0,c.applyStylesForBreakpoints)(d.css`
        height: 32px;
        width: 32px;
      `,"group2")}

    ${"louisiana"===t?d.css`
            svg {
              width: 12px;
              height: auto;
            }
          `:d.css`
            svg {
              height: 20px;
              width: auto;
            }
          `};

    &:hover {
      background-color: ${e.interactive4.onInverseBG.hovered.value};

      ${!a&&d.css`
        svg {
          fill: #ffffff;
        }
      `}
    }

    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
      background-color: transparent;

      ${"louisiana"===t&&d.css`
        opacity: 1;

        svg {
          fill: ${e.button.unboxed.disabled.normal.content.value};
        }
      `}
    }
  `}
`;e.s(["default",0,({handleArrowClick:e,isLeftArrowDisabled:t=!1,isRightArrowDisabled:a=!1,isInverse:l,variant:o="texas",isSponsored:i,ariaLiveMessage:n})=>{let d=e=>{let t="left"===e?"Previous Page":"Next Page";return n?"beginning"===n?"right"===e?`${t}, beginning of schedule`:t:`${t}, ${"left"===e?"previous":"next"} in schedule`:t};return(0,s.jsxs)(u,{$isInverse:l,$variant:o,$isSponsored:i,children:[(0,s.jsx)(p,{$variant:o,"data-testid":"left-arrow",disabled:t,onClick:()=>e("left"),"aria-label":d("left"),children:(0,s.jsx)(r.default,{name:"arrows:chevron-left"})}),(0,s.jsx)(p,{$variant:o,"data-testid":"right-arrow",disabled:a,onClick:()=>e("right"),"aria-label":d("right"),children:(0,s.jsx)(r.default,{name:"arrows:chevron-right"})})]})}],44115)},900324,160763,e=>{"use strict";var t=e.i(391398),a=e.i(191788),l=e.i(445793),o=e.i(885082),i=e.i(812345),n=e.i(494726),s=e.i(69286),r=e.i(705832),d=e.i(828564),c=e.i(730943),u=e.i(895270),p=e.i(866417),g=e.i(44115),f=e.i(303764);let S=e=>{let{type:o,title:s,sectionTitleProps:d,testId:S=o,content:m=[],innerCollections:h=[],paginationData:y,sectionNumber:T=0,titleAsHeadingTag:I=!0,isSponsored:_=!1,audioPageType:v="",analyticsGroupNameOverride:$,controlButtonsPortalRef:b,scrollContainerRef:x,isFullWidth:A=!1,withMarginBottom:w}=e,C=!(0,u.useDarkMode)()&&(0,n.getIsPromoSection)(e),N=(0,n.getIsSectionInverse)(e)&&!C,k=(0,n.getHasControlButtons)(e),O=(0,n.getShowSectionTitle)(e),E=(0,n.isSectionTypeIncluded)(o,i.SECTIONS_WITH_PROMO_TITLE)?"promoHeadline":"default",G=d?.link??"",R=(0,n.getSponsorAdTargetingValues)({inverse:N,type:o,sectionTitle:s||"",content:m}),{scrollStatus:B,onArrowClick:H}=(0,p.useScrollSnap)(x),{isLeftScrollAvailable:W,isRightScrollAvailable:L}=B,[F,j]=(0,a.useState)(!1),{sectionTitleAnalytics:D}=(0,l.useAnalyticsGroupProperties)({audioPageType:v,sectionNumber:T,content:m,innerCollections:h,link:G,paginationData:y,sectionTitleProps:d,title:s,type:o,analyticsGroupNameOverride:$});return(0,a.useEffect)(()=>{j(!!b?.current)},[b]),(0,t.jsxs)(t.Fragment,{children:[O&&(0,t.jsx)(f.default,{hasSponsorAdSlot:(0,n.isSectionTypeIncluded)(o,i.SECTIONS_WITH_SPONSOR_AD_SLOT),variant:E,isInverse:N,titleAsHeadingTag:I,testId:S,title:s,href:G,hasControlButtons:k,isFullWidth:A,...k&&{controlButtonsPortalRef:b},analytics:D,isSponsored:_,...R&&{sponsorAdTargetingValues:R},withMarginBottom:w}),k&&F&&b?.current&&(0,t.jsx)(t.Fragment,{children:(0,c.createPortal)((0,t.jsx)(r.SectionChevronContainerStyled,{$isInverse:N,$isSponsored:_,children:(0,t.jsx)(g.default,{isSponsored:_,isLeftArrowDisabled:!W,isRightArrowDisabled:!L,isInverse:N,handleArrowClick:H,variant:o})}),b.current)})]})};e.s(["default",0,S],160763),e.s(["default",0,e=>{let{type:c,title:u,sectionTitleProps:p,testId:g=c,content:f=[],innerCollections:m=[],paginationData:h,isInverse:y=!1,sectionNumber:T=0,style:I,as:_="section",audioPageType:v="",emptyContentComponent:$=null,analyticsGroupNameOverride:b}=e,x=(0,a.useRef)(null),[A,w]=(0,o.useCallbackRef)(),C=(0,a.useRef)(null),N=(0,s.useIsSectionEnabled)(c,e.title),k=(0,n.getIsSectionInverse)(e),O="dark"===I||y||(0,n.isSectionTypeIncluded)(c,i.SECTIONS_WITH_INSET_PADDING),E=!(0,n.isSectionTypeIncluded)(c,i.SECTIONS_WITHOUT_OUTER_MARGIN)&&!k,G=!(0,n.isSectionTypeIncluded)(c,i.SECTIONS_WITHOUT_LAST_SECTION_MARGIN),R=(0,n.isSectionTypeIncluded)(c,i.SECTIONS_WITH_OWN_ANALYTICS_DATASET),B=(0,n.isSectionTypeIncluded)(c,i.SECTIONS_SHOWING_SEPARATOR_WHEN_FIRST),H=i.SECTIONS_WITH_LENGTH.includes(c)?`-${f.length}`:"",W=`${g}-section-outer${H}`,L=`${g}-section${H}`,F=p?.link??"",{dataset:j}=(0,l.useAnalyticsGroupProperties)({audioPageType:v,sectionNumber:T,content:f,innerCollections:m,link:F,paginationData:h,sectionTitleProps:p,title:u,type:c,analyticsGroupNameOverride:b});return(0,n.isValidSectionType)(c)?N?f.length||m.length?(0,t.jsx)(r.SectionOuterStyled,{"data-testid":W,$isInverse:k,$withPadding:O,$withMargin:E,$hasLastSectionMargin:G,$showSeparatorWhenFirst:B,as:_,...R?{}:{...j},children:(0,t.jsxs)(r.SectionStyled,{"data-testid":L,$minWidthZero:"quebec"===c,children:[(0,t.jsx)(S,{...e,scrollContainerRef:A,scrollableContentRef:x,controlButtonsPortalRef:C}),(0,t.jsx)(d.default,{...e,scrollContainerRef:w,scrollableContentRef:x,controlButtonsPortalRef:C})]})}):$:null:$}],900324)}]);