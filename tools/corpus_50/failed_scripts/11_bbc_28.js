// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0tj0rs7r61qcu.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0tj0rs7r61qcu.js:773: SyntaxError (773:11): identifier starts immediately after numeric literal
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,146904,e=>{"use strict";var t=e.i(391398),n=e.i(191788),i=e.i(184919),o=e.i(959560),a=e.i(459949),r=e.i(36480),l=e.i(519894),s=e.i(993895),d=e.i(57988),c=e.i(704570);let p=(0,n.createContext)({}),{Provider:u}=p,g=({value:e,children:n})=>(0,t.jsx)(u,{value:e,children:n});var h=e.i(974428);let m={$type:"contained",$marginBottom:["s","s","s","s","s","s"]},f={$type:"wide",$marginBottom:["s","s","s","s","s","s"]},y={$margin:["0 16px 0","0 16px",void 0,void 0,void 0,void 0]};var x=e.i(346120);let b={$type:"callout",$marginTop:["l","l","l","l","l","l"],$marginBottom:["l","l","l","l","l","l"]};var S=e.i(218599);let w={$type:"contained",$marginTop:["m","m","m","m","m","m"],$marginBottom:["s","s","s","s","s","s"]};var v=e.i(793897),$=e.i(150443);let C={$type:"contained",$marginBottom:["m","m","l","l","l","l"],$marginTop:["m","m","l","l","l","l"]},k={$type:"withoutMargin",$marginBottom:["m","m","l","l","l","l"],$marginTop:["m","m","l","l","l","l"]};var j=e.i(743718);let _={$type:"contained",$marginBottom:["s","s","s","s","s","s"]};var T=e.i(160200),I=e.i(319678),N=e.i(566025),B=e.i(403052),L=e.i(117191),M=e.i(108019),P=e.i(119081),D=e.i(764183);let E={$type:"contained",$marginBottom:["m","m","l","l","l","l"]};var R=e.i(876278),F=e.i(581221),O=e.i(753630),A=e.i(863429),H=e.i(251602);L.default,D.default,F.default,A.default,H.Video;let U=({topics:e})=>e.length?(0,t.jsx)(M.ContainerStyled,{"data-component":"tags",$type:"contained",$marginTop:["m","m","l","l","l","l"],$marginBottom:["m","m","l","l","l","l"],children:(0,t.jsx)(A.default,{"data-testid":"tagList",topics:e})}):null,z=({model:e,type:n})=>{let i=e.blocks.find(e=>"caption"===e.type),o=e.emphasiseImage?R.heroImageContainerProps:R.imageContainerProps;return i&&(o={...o,$marginBottom:["none","none","none","none","none","none"]}),(0,t.jsxs)("figure",{children:[(0,t.jsx)(M.ContainerStyled,{"data-component":"image-block",...o,children:(0,t.jsx)(F.default,{model:e,type:n,isInverse:!1})}),i&&(0,t.jsx)(M.ContainerStyled,{"data-component":"caption-block",...E,children:(0,t.jsx)(D.default,{model:i.model,type:i.type})})]})},Y=({model:e,type:n})=>{let i=e.blocks.find(e=>"caption"===e.type),o=O.playerContainerProps;return i&&(o={...o,$marginBottom:["none","none","none","none","none","none"]}),(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(M.ContainerStyled,{"data-component":"video-block","data-testid":"fabl-video-container",...o,children:(0,t.jsx)(H.Video,{model:e,type:n})}),i&&(0,t.jsx)(P.FlowElementsProvider,{value:!1,children:(0,t.jsx)(M.ContainerStyled,{"data-component":"caption-block",...E,children:(0,t.jsx)(D.default,{model:i.model,type:i.type})})})]})},G={advertisement:[({incrementedType:e})=>{let n=e?.startsWith("mid");return e?(0,t.jsx)(L.default,{type:e,showPlaceholder:n}):null},"advertisement-block"],audio:[Y,"audio-block"],byline:[h.default,"byline-block",m],callout:[x.default,"callout-block",b],embed:[a.Embed,"embed-block",I.socialContainerProps],group:[S.default,"group-block",{$type:"contained",$marginBottom:["m","m","l","l","l","l"]}],headline:[v.default,"headline-block",w],image:[z,"image-block"],include:[a.Include,"include-block",I.socialContainerProps],links:[$.default,"links-block",{$type:"contained",$marginBottom:["m","m","l","l","l","l"],$marginTop:["m","m","l","l","l","l"]}],orderedList:[j.default,"ordered-list-block",C],quote:[T.default,"quote-block",_],social:[N.default,"social-block",I.socialContainerProps],subByline:[h.default,"subByline-block",m],subheadline:[v.default,"subheadline-block",w],text:[B.default,"text-block",{$type:"contained",$marginBottom:["s","s","s","s","s","s"]}],unorderedList:[j.default,"unordered-list-block",C],video:[Y,"video-block"]},V={ohio:"Related",texas:"Watch"};var W=e.i(610503),q=e.i(542383),X=e.i(232854);let Q=({isNewsArticle:e})=>{let[i,o]=(0,n.useState)(!1),[a,r]=(0,n.useState)(!1),l=(0,X.useIsAdsServiceEnabled)(),{allowAdvertising:s=!0}=(0,c.usePageData)(),{dotcom:{hasTaboolaConsent:d}}=(0,q.useConsent)(),p=e?"taboola-below-article---news":"taboola-below-article",u=e?"Below Article - News":"Below Article";return(0,n.useEffect)(()=>{let e=(0,W.default)(()=>{window.scrollY>=document.body.scrollHeight/2&&o(!0)},25,{leading:!0,trailing:!0});return window.addEventListener("scroll",e),()=>{window.removeEventListener("scroll",e)}},[]),(0,n.useEffect)(()=>{l&&s&&d&&i&&r(!0)},[l,s,d,i]),(0,n.useEffect)(()=>{a&&(window._taboola=window._taboola||[],window._taboola.push({mode:"alternating-thumbnails-a",container:p,placement:u,target_type:"mix"}),window._taboola.push({flush:!0}))},[a,p,u]),(0,t.jsx)("div",{children:(0,t.jsx)("div",{id:p})})};var K=e.i(812345),J=e.i(900324),Z=e.i(855778);let ee=({sectionProps:e,index:n,analyticsGroupNameOverride:i=""})=>{let o=K.SECTIONS_WITH_LAYOUT.includes(e.type)?Z.default:J.default;return(0,t.jsx)(o,{layout:"single-column",sectionNumber:n,...e,titleAsHeadingTag:!1,as:"aside",title:V[e.type]||"More from the BBC",analyticsGroupNameOverride:i})};var et=e.i(444412),en=e.i(671627);function ei(){return(0,n.useContext)(p)}let eo=function(e){let t=(0,X.useIsAdsServiceEnabled)(),{allowAdvertising:i=!0}=(0,c.usePageData)(),o=(0,n.useRef)(!1);(0,n.useEffect)(()=>{if(null!==t&&e.current){let n=t&&i;n&&!o.current&&(e.current.requestAd(),o.current=!0),n||e.current.closePlaceholder()}},[t,i,e])};var ea=e.i(649091),er=e.i(786735);let el=({topics:e=[],contents:i,onwardJourney:o=[]})=>{let a=ei(),r=(0,en.useClientsideElectionBanner)(i),s=(0,l.useFeatureFlag)("legacy-article-rendering-logic"),d=(0,n.useRef)(null);return eo(d),(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(L.default,{type:"top",deferRequest:!0,showPlaceholder:!0,forwardedAdRef:d}),r&&(0,t.jsx)(ea.default,{data:r}),(0,t.jsxs)("article",{children:[s?(0,et.renderComponents)(i,a):(0,t.jsx)(er.default,{layout:"single-column",blocks:i}),(0,t.jsx)(U,{topics:e})]}),o.map((e,i)=>(0,t.jsxs)(n.Fragment,{children:[(0,t.jsx)(ee,{sectionProps:e,index:i}),0===i&&(0,t.jsx)(Q,{isNewsArticle:!0})]},i))]})};var es=e.i(84541),ed=e.i(160709),ec=e.i(490602),ep=e.i(77694),eu=e.i(760814),eg=e.i(339228);let eh=eu.default.div.withConfig({displayName:"TravellingArticlePageButtons.styles__TravellingArticlePageButtonsStyled",componentId:"sc-9936148d-0"})`
  ${({theme:e,$isVisible:t})=>eu.css`
    display: none;
    position: fixed;
    right: 0;
    bottom: 48px;
    z-index: ${e.zIndex.level1};
    flex-direction: column;
    align-items: center;
    padding: 8px;
    background-color: #ffffff;
    border: 1px solid #d2d4d6;
    box-shadow: 0 4px 12px rgba(32, 34, 36, 0.18);
    opacity: ${+!!t};
    pointer-events: ${t?"auto":"none"};
    transform: translateY(${t?"0":"12px"});
    transition:
      opacity 180ms ease,
      transform 180ms ease;

    > * + * {
      margin-top: 8px;
    }

    button {
      position: relative;
      min-width: 32px;
      min-height: 32px;
      justify-content: center;

      &::before {
        content: '';
        position: absolute;
        top: -4px;
        right: -6px;
        bottom: -4px;
        left: -18px;
      }
    }

    button[data-testid='socialShareTriggerButton']::before {
      top: -18px;
      bottom: -2px;
    }

    button[data-testid='saveButton']::before {
      top: -2px;
      bottom: -18px;
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        display: flex;
      `,"group1","group2")};
  `}
`,em=({isVisible:e=!0})=>{let[i,o]=(0,n.useState)(!1),{pageTitle:a}=(0,c.usePageData)();return(0,t.jsxs)(eh,{$isVisible:e,"data-testid":"travelling-article-page-buttons",children:[(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(ec.default,{trigger:"click",title:a||"",iconOnly:!0}),(0,t.jsx)(ep.SaveButtonWrapper,{children:(0,t.jsx)(ed.default,{isInverse:!1,size:"small",withoutText:!0})})]}),!1]})};var ef=e.i(530342),ey=e.i(631546),ex=e.i(939648),eb=e.i(453784),eS=e.i(225220),ew=e.i(263773),ev=e.i(946861),e$=e.i(303854);let eC=eu.css`
  font-size: 16px;
  line-height: 24px;
`,ek=eu.default.div.withConfig({displayName:"BylineListicle.styles__BylineListicleStyled",componentId:"sc-63e5151a-0"})`
  display: grid;
  grid-template-areas: 'meta';
  row-gap: 4px;

  ${eS.ContributorsWrapperStyled} {
    max-width: 100%;
    width: auto;
  }

  ${eS.TimeContainerStyled} {
    grid-area: auto;
    ${eC}
  }

  ${eS.AuthorNameStyled}, ${eS.RoleAndLocationStyled}, ${eS.SeparatorStyled} {
    ${eC}
  }
`,ej=eu.default.div.withConfig({displayName:"BylineListicle.styles__BylineListicleMetaStyled",componentId:"sc-63e5151a-1"})`
  grid-area: meta;
  display: flex;
  flex-wrap: nowrap;
  align-items: baseline;
  /* stylelint-disable-next-line plugin/no-unsupported-browser-features */
  column-gap: 4px;
  row-gap: 4px;
`,e_=eu.default.div.withConfig({displayName:"BylineListicle.styles__BylineListicleContributorsStyled",componentId:"sc-63e5151a-2"})`
  min-width: 0;
`,eT=({testId:e="byline",model:n,type:i})=>{let{model:{timestamp:o=""}={}}=n.blocks.find(({type:e})=>"timestamp"===e)||{},a=(0,ev.bylineDataMapper)({model:n,type:i}),r=!!o,l=!!a.length;return(0,t.jsx)(ek,{"data-testid":e,children:(0,t.jsxs)(ej,{children:[r&&(0,t.jsx)(eS.TimeContainerStyled,{suppressHydrationWarning:!0,dateTime:(0,e$.formatTimestamp)(o,"seo"),children:(0,e$.formatTimestamp)(o,"long")}),r&&l&&(0,t.jsx)(eS.SeparatorStyled,{"aria-hidden":"true",children:"|"}),l&&(0,t.jsx)(e_,{children:(0,t.jsx)(ew.Contributors,{contributors:a,testId:`${e}-contributors`})})]})})};var eI=e.i(854300),eN=e.i(217256),eB=e.i(485768),eL=e.i(244412),eM=e.i(120012);let eP=eu.default.div.withConfig({displayName:"components.styles__CustomComponentStyled",componentId:"sc-4e7abdf9-0"})`
  display: grid;
  row-gap: 8px;
`,eD=(0,eu.default)(eP).withConfig({displayName:"components.styles__ImageWithCaptionStyled",componentId:"sc-4e7abdf9-1"})`
  position: relative;
`,eE=eu.default.div.withConfig({displayName:"components.styles__ImageCaptionOverlayStyled",componentId:"sc-4e7abdf9-2"})`
  background-color: rgb(0 0 0 / 70%);
  bottom: 0;
  box-sizing: border-box;
  inset-inline-end: 0;
  inset-inline-start: auto;
  line-height: normal;
  max-width: 100%;
  padding: 8px 12px;
  position: absolute;
  text-align: right;
  width: fit-content;
  z-index: 2;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      background-color: transparent;
      inset-inline-start: 0;
      width: 100%;
    `,"group4")};

  && figcaption {
    color: #e6e8ea;
    padding: 0;
    font-family: ${({theme:e})=>e.fontFamilies.bbcReithSans} !important;
  }

  && figcaption * {
    color: #e6e8ea !important;
  }
`,eR=eu.default.div.withConfig({displayName:"components.styles__ButtonsStyled",componentId:"sc-4e7abdf9-3"})`
  display: flex;
  gap: 12px;
  padding: 4px 0;
`;var eF=e.i(253772),eO=e.i(195214);let eA=(e,t=0)=>{let n=e+t;return eu.css`
    max-height: max(${420}px, calc(100vh - ${n}px));
    max-height: max(${420}px, calc(100svh - ${n}px));
  `},eH=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroStyled",componentId:"sc-a542f58a-0"})`
  position: relative;
  width: 100%;
  z-index: 1;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      z-index: auto;
    `,"group4")};
`,eU=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroImageStyled",componentId:"sc-a542f58a-1"})`
  background-color: #141414;
  position: relative;
  width: 100%;

  &::after {
    background: linear-gradient(to bottom, transparent 0%, #141414 100%);
    content: '';
    inset-block-end: 0;
    inset-inline: 0;
    height: 70%;
    pointer-events: none;
    position: absolute;
    z-index: 1;
  }

  & > * {
    margin: 0;
    width: 100%;
  }

  padding-block-end: 150px;

  &::after {
    inset-block-end: 150px;
  }

  ${eE} {
    background-color: transparent;
  }

  @media screen and (min-width: ${eO.breakpoints.group5[0]}px) {
    && ${eE} figcaption,
    && ${eE} figcaption * {
      color: #afb1b4 !important;
    }
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      ${eM.ImageCardStyled} {
        margin-inline: 0;
      }

      /* Show the caption top right in a semi-transparent box, clear of the overlaid title. */
      ${eE} {
        background-color: rgb(0 0 0 / 50%);
        bottom: auto;
        inset-inline-end: 0;
        inset-inline-start: auto;
        text-align: right;
        top: 0;
        width: fit-content;
      }
    `,"group4")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding-block-end: 200px;

      &::after {
        height: 200px;
        inset-block-end: 200px;
      }
    `,"group3")};

  img {
    display: block;
    width: 100%;
  }

  ${eM.ImageCardStyled} {
    overflow: hidden;
    ${eA(343)};
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      ${eM.ImageCardStyled} {
        ${eA(183)};
      }
    `,"group4")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      ${eM.ImageCardStyled} {
        ${eA(183,200)};
      }
    `,"group3")};

  /* Like the subsection images, fill the viewport below the header and top advert. */
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding-block-end: 70px;

      &::after {
        height: 70%;
        inset-block-end: 70px;
      }

      ${eM.ImageCardStyled} {
        height: max(${420}px, calc(100vh - ${143}px));
        height: max(${420}px, calc(100svh - ${143}px));
        max-height: none;
      }

      img {
        height: 100%;
        object-fit: cover;
      }
    `,"group2")};
`,ez=eu.default.h1.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroTitleStyled",componentId:"sc-a542f58a-2"})`
  ${({theme:e})=>eu.css`
    color: #e6e8ea;
    font-family: ${e.fontFamilies.bbcReithSerif};
    font-size: 38px;
    line-height: 44px;
    margin: 0;
    padding-left: 53px;
    padding-top: 40px;
    padding-bottom: 16px;
    position: relative;
    width: 70%;
    max-width: 700px;
    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        font-size: 32px;
        line-height: 38px;
        width: calc(100% - 16px);
        padding-left: 8px;
        text-align: center;
      `,"group2")};
    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        font-size: 32px;
        line-height: 38px;
      `,"group3")};
  `}
`,eY=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroBodyIntroStyled",componentId:"sc-a542f58a-3"})`
  ${({theme:e})=>eu.css`
    color: #e6e8ea;
    padding-left: 53px;
    padding-bottom: 16px;
    position: relative;
    width: 70%;

    max-width: 700px;

    & * {
      color: #e6e8ea !important;
    }

    && p {
      font-family: ${e.fontFamilies.bbcReithSans} !important;
      font-size: 16px;
      line-height: 24px;
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        box-sizing: border-box;
        padding-inline: 8px;
        text-align: center;
        width: 100%;
      `,"group2")};
  `}
`,eG=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroOverlayStyled",componentId:"sc-a542f58a-4"})`
  bottom: 0;
  inset-inline: 0;
  position: absolute;
  width: 100%;
  z-index: 2;
`,eV=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroAdStyled",componentId:"sc-a542f58a-5"})`
  align-items: center;
  display: ${({$isHidden:e})=>e?"none":"flex"};
  gap: 8px;
  padding-left: 53px;
  padding-block-end: 16px;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      justify-content: center;
      padding-inline: 24px;
    `,"group2")};
`,eW=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroButtonsStyled",componentId:"sc-a542f58a-6"})`
  ${({theme:e})=>eu.css`
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    padding-left: 53px;
    padding-block-end: 8px;

    && > button,
    && > ${eF.PopoverWrapperStyled} > :first-child > button {
      align-items: center;
      background-color: transparent;
      border: 1px solid ${e.meatballButton.default.inverse.stroke.value};
      border-radius: 50%;
      box-sizing: border-box;
      display: inline-flex;
      height: 44px;
      justify-content: center;
      padding: 0;
      width: 44px;
      &:hover {
        background-color: ${e.meatballButton.hover.inverse.background.value};
        outline: none;
      }
      /* Button exposes its isSelected prop as data-selected. */
      &[data-selected='true'] {
        background-color: ${e.meatballButton.pressed.inverse.background.value};
        outline: none;

        /* Beat the article-wide white "& *" rule, which also targets the svg's paths. */
        svg,
        svg * {
          color: ${e.meatballButton.pressed.inverse.content.value} !important;
        }
      }
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        justify-content: center;
        padding-inline: 24px;
        padding-block-end: 16px;
      `,"group2")};

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        padding-block-end: 16px;
      `,"group3")};
  `}
`,eq=eu.default.div.withConfig({displayName:"ListicleLayoutHero.styles__ListicleLayoutHeroAdSlotStyled",componentId:"sc-a542f58a-7"})`
  margin-left: -84px;
`,eX=(e,n,i=e.type)=>{let o=n[e.type];return o?(0,t.jsx)(o,{type:e.type,model:e.model},i):null},eQ=({image:e,title:i,bodyIntroBlocks:o=[],contentBlocks:a,isArticleSponsored:r})=>{let[l,s]=(0,n.useState)(null);return(0,eL.useArticleEagerImage)(e),(0,t.jsx)(eH,{children:(0,t.jsxs)(eU,{children:[eX(e,a),(0,t.jsxs)(eG,{children:[i&&(0,t.jsx)(ez,{children:i}),r&&(0,t.jsx)(eV,{$isHidden:0===l,children:(0,t.jsx)(eq,{children:(0,t.jsx)(L.default,{type:"spo_1",onAdvertRendered:e=>{s(e)}})})}),o.length>0&&(0,t.jsx)(eY,{"data-testid":"hero-body-intro",children:o.map((e,t)=>eX(e,a,`body-intro-${t}`))}),(0,t.jsxs)(eW,{"data-article-page-buttons":!0,"data-testid":"hero-article-page-buttons",children:[(0,t.jsx)(ec.default,{withoutPaddingInline:!0,iconPosition:"right",trigger:"click",isButtonInverse:!0,isPopoverLight:!0,title:i||"",isOnLeftEdge:!0,iconOnly:!0}),(0,t.jsx)(ed.default,{isInverse:!0,iconPosition:"right",alignment:"bottom-left",withoutText:!0})]})]})]})})};var eK=e.i(145707),eJ=e.i(518628);let eZ=eu.default.div.withConfig({displayName:"PortraitVideoConstraint",componentId:"sc-a369fe74-0"})`
  ${({orientation:e})=>"portrait"===e&&`
      max-width: calc(85vh * 9 / 16);
      margin: 0 auto;
    `}
`,e0=({model:e,type:n,captionPosition:i="below"})=>{let o=e.blocks.find(e=>"caption"===e.type),a="overlay"===i;return(0,t.jsxs)(eD,{as:"figure","data-travelling-actions-obscures":"true",children:[(0,t.jsx)(F.default,{model:e,type:n,isInverse:!1,showCredit:!a,captionOverlay:o&&a?(0,t.jsx)(eE,{"data-testid":"image-caption-overlay",children:(0,t.jsx)(D.default,{model:o.model,type:o.type})}):void 0}),o&&!a&&(0,t.jsx)(D.default,{model:o.model,type:o.type})]})};(0,eK.forwardLayout)(()=>{let{pageTitle:e}=(0,c.usePageData)();return(0,t.jsx)(eI.default,{dataComponent:"ctas-block",marginTop:32,marginBottom:32,group2:{marginTop:24,marginBottom:24},children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:6,colSpan:12,group5:{colStart:4,colSpan:13},group4:{colStart:1,colSpan:14},group3:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:(0,t.jsxs)(eR,{children:[(0,t.jsx)(ec.default,{withoutPaddingInline:!0,iconPosition:"right",trigger:"click",isInverse:!0,isButtonInverse:!0,title:e||"",isOnLeftEdge:!0}),(0,t.jsx)(ed.default,{isInverse:!0,iconPosition:"right",alignment:"bottom-left"})]})})})})});var e1=e.i(235680),e2=e.i(421237),e4=e.i(65739),e3=e.i(203828);let e6=eu.default.div.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuContainerStyled",componentId:"sc-e53972cb-0"})`
  --site-header-height: ${({$headerHeight:e})=>e}px;

  position: sticky;
  top: var(--site-header-height);
  width: 174px;
  z-index: 5;
  margin-top: 16px;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      top: 66px;
    `,"group4")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      top: 50px;
      width: 300px;
    `,"group1","group2")};
`,e8=eu.default.div.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuAdStyled",componentId:"sc-e53972cb-1"})`
  height: 80px;
  width: 100%;
  margin-left: -34px;
  display: ${({$isHidden:e})=>e?"none":"block"};
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      margin-left: -160px;
    `,"group2")};
`,e5=eu.default.div.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuAdSlotStyled",componentId:"sc-e53972cb-2"})``,e9=eu.default.nav.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuStyled",componentId:"sc-e53972cb-3"})`
  align-self: start;
  background-color: #000;
  box-sizing: border-box;
  color: #fff;
  /* Fill the viewport below the sticky header; dvh tracks the iOS Safari toolbar showing/hiding */
  height: calc(100vh - var(--site-header-height));
  height: calc(100dvh - var(--site-header-height));
  padding: 32px 18px 18px 18px;
  position: relative;
  pointer-events: ${({$isCollapsed:e})=>e?"none":"auto"};
  transform: ${({$isCollapsed:e})=>e?"translateX(-100%)":"translateX(0)"};
  transition: transform 300ms ease;
  width: 100%;
  z-index: 1;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      height: calc(100vh - var(--site-header-height) + 16px);
      height: calc(100dvh - var(--site-header-height) + 16px);
    `,"group1","group2")};
`,e7=eu.default.div.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuScrollContentStyled",componentId:"sc-e53972cb-4"})`
  /* Nav height minus its 16px vertical padding. */
  height: 100%;
  overflow-x: hidden;
  overflow-y: auto;
  overscroll-behavior: contain;
  /* Keep scrolling but never show a scrollbar. */
  scrollbar-width: none;

  &::-webkit-scrollbar {
    display: none;
  }
`,te=eu.default.div.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuTopContentStyled",componentId:"sc-e53972cb-5"})`
  background-color: #000;
  position: sticky;
  top: 0;
  z-index: 1;
`,tt=eu.default.button.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuCollapseButtonStyled",componentId:"sc-e53972cb-6"})`
  align-items: center;
  background: #ffffff;
  border: 0;
  border-radius: 50%;
  color: #000000 !important;
  cursor: pointer;
  display: flex;
  height: 32px;
  justify-content: center;
  box-shadow: 0 2px 6px rgb(0 0 0 / 20%);
  opacity: ${({$isVisible:e})=>+!!e};
  padding: 0;
  pointer-events: ${({$isVisible:e})=>e?"auto":"none"};
  position: absolute;
  right: -16px;
  top: 16px;
  width: 32px;
  transition: opacity 300ms ease;

  /* Keep the icon visible against article-wide inverse text colors. */
  && svg,
  && svg * {
    color: #000000 !important;
  }

  svg {
    height: 16px;
    width: 16px;
  }
`,tn=eu.default.button.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuReopenButtonStyled",componentId:"sc-e53972cb-7"})`
  align-items: center;
  background: #ffffff;
  border: 0;
  border-radius: 999px;
  color: #000000 !important;
  cursor: pointer;
  display: inline-flex;
  gap: 4px;
  font-family: ${({theme:e})=>e.fontFamilies.bbcReithSans};
  font-size: 14px;
  font-weight: 400;
  left: 16px;
  box-shadow: 0 2px 6px rgb(0 0 0 / 20%);
  opacity: ${({$isVisible:e})=>+!!e};
  padding: 8px 16px;
  pointer-events: ${({$isVisible:e})=>e?"auto":"none"};
  position: absolute;
  top: 16px;
  transform: ${({$isVisible:e})=>e?"translateX(0)":"translateX(-100%)"};
  transition:
    opacity 300ms ease,
    transform 300ms ease;
  text-decoration: none;
  white-space: nowrap;
  z-index: 2;

  /* Override the article's inverse colors on the label and SVG descendants. */
  && span {
    color: #000000 !important;
  }

  && svg,
  && svg * {
    color: #202224 !important;
  }

  &:hover span,
  &:focus-visible span {
    text-decoration: underline;
    text-underline-position: from-font;
  }

  svg {
    flex-shrink: 0;
    height: 13px;
    width: 9px;
  }
`,ti=eu.default.h2.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuHeadingStyled",componentId:"sc-e53972cb-8"})`
  ${({theme:e})=>eu.css`
    color: #fff;
    font-family: ${e.fontFamilies.bbcReithSerif};
    font-size: 22px;
    line-height: 25px;
    margin: 0 0 12px;
  `}
`,to=eu.default.ul.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuListStyled",componentId:"sc-e53972cb-9"})`
  list-style: none;
  margin: 0;
  padding: 0;

  li + li {
    margin-block-start: 16px;
  }
`,ta=eu.default.a.withConfig({displayName:"SubsectionsSideMenu.styles__SubsectionsSideMenuLinkStyled",componentId:"sc-e53972cb-10"})`
  ${({theme:e,$isActive:t})=>eu.css`
    color: ${t?"#e6e8ea !important":"#afb1b4 !important"};
    display: block;
    font-family: ${e.fontFamilies.bbcReithSerif};
    padding: 6px 0;
    text-decoration: ${t?"underline":"none"};
    line-height: 19px;
    font-weight: ${t?"bold":"500"};

    &:hover,
    &:focus-visible {
      text-decoration: underline;
      color: #e6e8ea !important;
    }
  `}
`,tr=({isMenuOpen:e,isArticleSponsored:i,onMenuOpenChange:o,sections:a,title:r})=>{let{showNav:l,headerHeight:s}=(0,n.useContext)(e2.HeaderStateContext),[d,c]=(0,n.useState)(),[p,u]=(0,n.useState)(null);return!function(e,t,i){let{asPath:o}=(0,e3.useRouter)(),a=o.split(/[?#]/)[0],r=(0,n.useRef)(new Set),l=t.findIndex(({id:t})=>t===e),s=t[l]?.id,d=t[l]?.label,c=t.length;(0,n.useEffect)(()=>{r.current.clear()},[a]),(0,n.useEffect)(()=>{let e;if(void 0===s||void 0===d)return;let t=()=>{window.clearTimeout(e),"hidden"===document.visibilityState||r.current.has(s)||(e=window.setTimeout(()=>{window.analytics.sendEvent({eventGrouping:"subsection_view",eventProperties:{group_name:i&&i>0?"sponsorship_page_sections":"in-article_sections",item_name:d,item_link:(0,e1.getAnalyticsFullUrl)(`${window.location.pathname}${window.location.search}#${s}`),item_position:l+1,group_item_count:c,item_type:"section"}}),r.current.add(s)},500))};return t(),document.addEventListener("visibilitychange",t),()=>{window.clearTimeout(e),document.removeEventListener("visibilitychange",t)}},[a,s,d,l,c,i])}(d,a,p),(0,n.useEffect)(()=>{let e=()=>{let e;a.forEach(t=>{let n=document.getElementById(t.id);n&&n.getBoundingClientRect().top<=ex.HEADER_DEFAULT_HEIGHT&&(e=t.id)}),c(t=>t===e?t:e)};return e(),window.addEventListener("scroll",e,{passive:!0}),window.addEventListener("resize",e),()=>{window.removeEventListener("scroll",e),window.removeEventListener("resize",e)}},[a]),(0,t.jsxs)(e6,{$showNav:l,$headerHeight:s,"data-show-navigation":l,children:[(0,t.jsxs)(e9,{$isCollapsed:!e,"aria-hidden":!e,"aria-label":"On this page",children:[(0,t.jsx)(tt,{type:"button","aria-label":"Hide full list","aria-expanded":e,$isVisible:e,onClick:()=>o(!1),children:(0,t.jsx)(e4.default,{name:"arrows:chevron-left","aria-hidden":"true"})}),(0,t.jsxs)(e7,{children:[(0,t.jsxs)(te,{children:[(0,t.jsx)(ti,{children:r}),i&&(0,t.jsx)(e8,{$isHidden:0===p,children:(0,t.jsx)(e5,{children:(0,t.jsx)(L.default,{type:"spo_2",onAdvertRendered:e=>{u(e)}})})})]}),(0,t.jsx)(to,{children:a.map(e=>(0,t.jsx)("li",{children:(0,t.jsx)(ta,{href:`#${e.id}`,$isActive:d===e.id,"aria-current":d===e.id?"location":void 0,onClick:t=>{var n,i;return n=e.id,i=e.label,void(t.preventDefault(),t.stopPropagation(),document.getElementById(n)?.scrollIntoView({behavior:"smooth",block:"start"}),window.analytics.sendEvent({eventGrouping:"navigation",eventProperties:{item_name:i,item_link:(0,e1.getAnalyticsFullUrl)(`${window.location.pathname}${window.location.search}#${n}`),group_name:p&&p>0?"sponsorship_section_menu":"in-article_nav",group_type:"sub_navigation",group_item_count:a.length.toString()}}))},children:e.label})},e.id))})]})]}),(0,t.jsxs)(tn,{type:"button",$isVisible:!e,"aria-label":"View full list",onClick:()=>o(!0),children:[(0,t.jsx)("span",{children:"View the full list"}),(0,t.jsx)(e4.default,{name:"arrows:chevron-right","aria-hidden":"true"})]})]})};var tl=e.i(426710);function ts(e){let[t,i]=(0,n.useState)(),o=(0,n.useCallback)(()=>{e.current&&i(e.current.getBoundingClientRect().height)},[e]);return(0,tl.default)(e,o),t}var td=e.i(52154),tc=e.i(991868),tp=e.i(190093),tu=e.i(342485);let tg=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleArticleStyled",componentId:"sc-16839882-0"})`
  && .dotcom-ad,
  && .dotcom-ad.active {
    background-color: transparent !important;
  }

  ${tc.CallOutBoxStyled} {
    background-color: #141618;

    & * {
      color: #e6e8ea !important;
    }
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      background-color: #141618;
      color: #e6e8ea;

      & * {
        color: #e6e8ea !important;
      }

      ${tc.CallOutBoxStyled} {
        background-color: #e6e8ea;
        color: #000000;

        & * {
          color: #000000 !important;
        }
      }
    `,"group4")};
`,th=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleArticleOverlayStyled",componentId:"sc-16839882-1"})`
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      background-color: rgb(0 0 0 / 50%);
      inset-block-end: 0;
      inset-block-start: 0;
      inset-inline: 0;
      pointer-events: none;
      position: fixed;
      z-index: 4;
    `,"group4")};
`,tm=eu.css`
  margin-inline: 0;
  max-width: none !important;
`,tf=eu.css`
  column-gap: 0;
  margin-inline: 0;
  max-width: none !important;
`,ty=eu.css`
  ${tu.ParagraphStyled},
  p {
    font-size: 16px;
    line-height: 24px;
  }

  ${tu.ParagraphStyled} a,
  p a,
  ${td.AnchorStyled} {
    font-size: 16px;
    line-height: 24px;
  }
`,tx=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleIntroStyled",componentId:"sc-16839882-2"})`
  background-color: #141414;
  color: #ffffff;
  padding-block-start: 16px;
  padding-block-end: 32px;

  ${ty};

  [data-component='listicle-intro-block'] > * {
    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        max-width: calc(100% - 92px);
      `,"group3")};

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        max-width: calc(100% - 48px);
      `,"group2")};
  }

  & * {
    color: #ffffff !important;
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding-block-start: 8px;
      padding-block-end: 16px;
    `,"group4")};
`,tb=({$height:e})=>(0,eg.applyStylesForBreakpoints)(eu.css`
      position: ${e?"sticky":"relative"};
      /* Pin only after the whole panel has scrolled into view. */
      top: ${e?`min(64px, calc(100svh - ${e}px))`:"auto"};
      z-index: 1;
    `,"group4"),tS=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleAdSlotWithLayoutStyled",componentId:"sc-16839882-3"})`
  background-color: #202224;
  box-sizing: border-box;
  display: grid;
  place-items: center;
  opacity: 1 !important;
  position: relative;
  z-index: 6;

  ${tb};

  & [data-component='advertisement-block'] {
    background-color: #202224 !important;
    border-bottom-color: #202224 !important;
    border-top-color: #202224 !important;

    ${tp.GridItemStyled} {
      grid-column: 1 / -1;
      justify-self: center;

      > div > div {
        padding-top: 8px;
      }
    }
  }
`,tw=eu.css`
  grid-column: 1 / -1 !important;
  grid-row: 1 !important;
`,tv=eu.css`
  grid-column: 1 / -1 !important;
  grid-row: 1 !important;
  align-self: start;
  justify-self: end;

  position: relative !important;
  width: ${500}px;
  z-index: 2 !important;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-column: 1 !important;
      grid-row: 2 !important;
      margin-block-start: calc(-1 * ${"calc(0.25 * (100svh - 32px) + 32px)"});
      position: static !important;
      width: 100%;
    `,"group4")};
`,t$="calc(100dvh - 64px)",tC=eu.keyframes`
  0%,
  100% {
    opacity: 0;
  }

  20%,
  80% {
    opacity: 1;
  }
`,tk=eu.keyframes`
  from {
    transform: translateY(${t$});
  }

  to {
    transform: translateY(0);
  }
`,tj=eu.keyframes`
  0%,
  80% {
    opacity: 1;
  }

  100% {
    opacity: 0;
  }
`,t_=eu.keyframes`
  0% {
    opacity: 0;
  }

  20%,
  100% {
    opacity: 1;
  }
`,tT=eu.keyframes`
  from {
    translate: 0 0;
  }

  to {
    translate: 0 calc(-100lvh - ${32}px);
  }
`,tI=eu.default.span.withConfig({displayName:"LayoutRendererListicle.styles__ListicleSectionAnchorStyled",componentId:"sc-16839882-4"})`
  display: block;
  scroll-margin-top: ${64}px;
`,tN=eu.default.section.withConfig({displayName:"LayoutRendererListicle.styles__ListicleSectionStyled",componentId:"sc-16839882-5"})`
  /* Let fixed images crossfade without an opaque, scrolling section edge. */
  background-color: transparent;
  position: relative;
  view-timeline-name: --listicle-section;
  view-timeline-axis: block;

  &::after {
    background-color: #ffffff;
    content: '';
    inset-block: 0;
    inset-inline-end: 0;
    pointer-events: none;
    position: absolute;
    width: ${500}px;
    z-index: 1;
  }

  ${tb};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      background-color: #141414;
      padding-block-end: 32px;

      &::after {
        display: none;
      }
    `,"group4")};
`,tB=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleSectionStageStyled",componentId:"sc-16839882-6"})`
  overflow: visible;
  position: relative;

  & > * {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto;
    margin-inline: 0;
    max-width: none;
    min-height: 0;
    position: relative;
    width: 100%;
  }

  & > * > * {
    height: 100%;
    min-height: 0;
    position: relative;
  }

  & > * > *:first-child {
    z-index: 0;
  }

  & > * > *:last-child {
    z-index: 2;
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      min-height: 0;
      overflow: visible;
      position: static;

      & > * {
        grid-template-columns: 1fr;
        grid-template-rows: none;
        margin-inline: 0 !important;
        max-width: none !important;
      }

      & > * > * {
        height: auto;
        position: static;
      }
    `,"group4")};
`,tL=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleSectionImageStyled",componentId:"sc-16839882-7"})`
  background-color: #141414;
  display: flex;
  flex-direction: column;
  /* lvh keeps the fixed image a constant size as Safari's toolbar collapses. */
  height: calc(100vh - ${32}px);
  height: calc(100lvh - ${32}px);
  inset-block-start: ${({$isFirstSection:e})=>e?"auto":"64px"};
  inset-inline-end: ${({$isFirstSection:e})=>e?"auto":"500px"};
  inset-inline-start: ${({$isFirstSection:e})=>e?"auto":"0"};
  min-width: 0;
  opacity: ${({$isFirstSection:e})=>+!!e};
  pointer-events: none;
  position: ${({$isFirstSection:e})=>e?"relative":"fixed"};
  width: auto;
  z-index: 0;
  animation: none;

  @supports (animation-timeline: view()) {
    ${({$isFirstSection:e})=>e?eu.css`
            inset-block-start: ${64}px;
            inset-inline-end: ${500}px;
            inset-inline-start: 0;
            position: fixed;
            /* Scroll into place, then stay behind the next image for its full crossfade. */
            animation:
              ${tk} linear both,
              ${tj} linear both;
            animation-range:
              entry 0% entry ${t$},
              entry 0% exit 100%;
          `:eu.css`
            animation: ${tC} linear both;
            animation-range: entry 0% exit 100%;
          `}
    ${({$isFirstSection:e,$isLastImageSection:t})=>t&&eu.css`
        /* Release at the section's end, including the image's below-viewport overflow. */
        animation:
          ${e?tk:t_} linear both,
          ${tT} linear both;
        animation-range:
          ${e?eu.css`entry 0% entry ${t$}`:eu.css`entry 0% exit 100%`},
          exit -${32}px exit 100%;
      `}
    animation-timeline: --listicle-section;
  }

  & > * {
    display: flex;
    flex-direction: column;
    height: 100%;
    justify-content: flex-start;
    margin: 0;
    margin-inline: 0;
    min-height: 0;
    max-width: none;
    overflow: hidden;
    position: relative;
    width: 100%;
  }

  & > figure {
    display: block !important;
    grid-template-columns: none !important;
    row-gap: 0 !important;
    margin: 0;
    margin-inline: 0;
    max-width: none !important;
    width: 100%;
  }

  & > * > *:first-child {
    flex: 0 0 calc(100% - 32px);
    height: calc(100% - 32px) !important;
    min-height: 0;
    overflow: hidden;
    width: 100%;
  }

  img {
    display: block;
    height: 100%;
    object-fit: cover;
    transform: none;
    width: 100%;
  }

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      height: auto;
      inset: auto;
      opacity: 1;
      position: static;
      animation: none;
      width: 100%;

      & > * {
        height: auto;
        min-height: 100svh;
      }

      & > * > * {
        margin-inline: 0 !important;
        max-width: none !important;
      }

      & > * > *:first-child {
        flex: 0 0 calc(100svh - 32px);
        height: calc(100svh - 32px) !important;
        position: relative;

        &::after {
          background: linear-gradient(to bottom, transparent 0%, #141414 100%);
          content: '';
          inset-block-end: 0;
          inset-inline: 0;
          pointer-events: none;
          position: absolute;
          z-index: 1;
          height: 60vh;
        }
      }

      /* Show the caption at the top of the image, clear of the text that overlays the bottom. */
      ${eE} {
        background-color: rgb(0 0 0 / 50%);
        bottom: auto;
        inset-inline-end: 0;
        inset-inline-start: auto;
        text-align: right;
        top: 0;
        width: fit-content;
      }

      img {
        animation: none;
        transform: none;
      }
    `,"group4")};
`,tM=eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleSectionTextStyled",componentId:"sc-16839882-8"})`
  ${({$hasImage:e})=>eu.css`
    max-width: ${e?"none":"440px"};
    width: 100%;

    ${e&&eu.css`
      align-self: start;
      background-color: #ffffff;
      box-sizing: border-box;
      height: auto;
      overflow: visible;
      padding: 32px;
      position: relative;
      z-index: 2;

      ${ty};

      h2,
      h3,
      h4,
      h5,
      h6 {
        font-size: 28px;
        margin-block-end: 16px;
      }

      ${(0,eg.applyStylesForBreakpoints)(eu.css`
          min-height: 0;
          max-height: none;
          overflow: visible;
          padding: 0;
          position: static;
          background-color: transparent;
          color: #ffffff;

          & > * > * {
            margin-inline: 0;
            max-width: none;
            width: 100%;
          }

          & * {
            color: #ffffff !important;
          }
        `,"group4")};
    `}
  `}

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      box-sizing: border-box;
      max-width: 722px;
      margin-inline: auto;
      padding: 0;
      width: calc(100% - 32px);
    `,"group4")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      max-width: 570px;
    `,"group3")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      max-width: 400px;
    `,"group2")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding-block-end: 160px;
    `,"group3")};

  p + p {
    margin-block-start: 16px;
  }

  ${tc.CallOutBoxStyled} {
    margin-block: 16px;
  }
`;eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuContainerStyled",componentId:"sc-16839882-9"})`
  position: sticky;
  top: 96px;
  width: 300px;
  z-index: 5;
  margin-top: 16px;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      width: 174px;
    `,"group1","group2")};
`,eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuAdStyled",componentId:"sc-16839882-10"})`
  height: 80px;
  width: 100%;
`,eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuAdSlotStyled",componentId:"sc-16839882-11"})`
  background-color: #808080;
  height: 50px;
  overflow: hidden;
  width: 100px;
`,eu.default.nav.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuStyled",componentId:"sc-16839882-12"})`
  align-self: start;
  background-color: #000;
  color: #fff;
  max-height: calc(100svh - 112px);
  padding: 16px;
  position: relative;
  pointer-events: ${({$isCollapsed:e})=>e?"none":"auto"};
  transform: ${({$isCollapsed:e})=>e?"translateX(-100%)":"translateX(0)"};
  transition: transform 300ms ease;
  width: 100%;
  z-index: 1;
`,eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuScrollContentStyled",componentId:"sc-16839882-13"})`
  max-height: calc(100svh - 144px);
  overflow-x: hidden;
  overflow-y: auto;
  overscroll-behavior: contain;
`,eu.default.div.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuTopContentStyled",componentId:"sc-16839882-14"})`
  background-color: #000;
  position: sticky;
  top: 0;
  z-index: 1;
`,eu.default.button.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuCollapseButtonStyled",componentId:"sc-16839882-15"})`
  align-items: center;
  background: #ffffff;
  border: 0;
  border-radius: 50%;
  color: #000000 !important;
  cursor: pointer;
  display: flex;
  height: 32px;
  justify-content: center;
  box-shadow: 0 2px 6px rgb(0 0 0 / 20%);
  opacity: ${({$isVisible:e})=>+!!e};
  padding: 0;
  pointer-events: ${({$isVisible:e})=>e?"auto":"none"};
  position: absolute;
  right: -16px;
  top: 16px;
  width: 32px;
  transition: opacity 300ms ease;

  svg {
    color: #000000 !important;
    height: 16px;
    width: 16px;
  }
`,eu.default.button.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuReopenButtonStyled",componentId:"sc-16839882-16"})`
  background: #ffffff;
  border: 0;
  border-radius: 999px;
  color: #000000 !important;
  cursor: pointer;
  font-family: ${({theme:e})=>e.fontFamilies.bbcReithSans};
  font-size: 14px;
  font-weight: 400;
  left: 16px;
  box-shadow: 0 2px 6px rgb(0 0 0 / 20%);
  opacity: ${({$isVisible:e})=>+!!e};
  padding: 8px 16px;
  pointer-events: ${({$isVisible:e})=>e?"auto":"none"};
  position: absolute;
  top: 0;
  transform: ${({$isVisible:e})=>e?"translateX(0)":"translateX(-100%)"};
  transition:
    opacity 300ms ease,
    transform 300ms ease;
  white-space: nowrap;
  z-index: 2;
`,eu.default.h2.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuHeadingStyled",componentId:"sc-16839882-17"})`
  ${({theme:e})=>eu.css`
    color: #fff;
    font-family: ${e.fontFamilies.bbcReithSerif};
    font-size: 22px;
    line-height: 25px;
    margin: 0 0 12px;
  `}
`,eu.default.ul.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuListStyled",componentId:"sc-16839882-18"})`
  list-style: none;
  margin: 0;
  padding: 0;

  li + li {
    margin-block-start: 16px;
  }
`,eu.default.a.withConfig({displayName:"LayoutRendererListicle.styles__ListicleMenuLinkStyled",componentId:"sc-16839882-19"})`
  ${({theme:e,$isActive:t})=>eu.css`
    color: #afb1b4 !important;
    display: block;
    font-family: ${e.fontFamilies.bbcReithSerif};
    padding: 6px 0;
    text-decoration: ${t?"underline":"none"};
    text-underline-offset: 4px;

    &:hover,
    &:focus-visible {
      text-decoration: underline;
    }
  `}
`;let tP={colStart:6,colSpan:14,group5:{colStart:4,colSpan:18},group4:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12}},tD=e=>(0,t.jsx)(e0,{...e,captionPosition:"overlay"});function tE(e){let t=e.model||{};return t.text?t.text:t.blocks?.map(tE).filter(Boolean).join(" ")||""}function tR(e){return"standalone"===e.type&&"text"===e.block.type&&!0===(e.block.model||{}).bodyIntro}let tF=(e,n,i=e.type)=>{let o=n[e.type];return o?(0,t.jsx)(o,{type:e.type,model:e.model},i):null},tO=({block:e,contentBlocks:n,isIntroBlock:i,isFirstSection:o,isLastImageSection:a})=>"standalone"===e.type?(0,t.jsx)(eI.default,{dataComponent:i?"listicle-intro-block":void 0,marginBottom:16,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{...tP,children:tF(e.block,n)})})}):(0,t.jsx)(tA,{block:e,contentBlocks:n,isFirstSection:o,isLastImageSection:a}),tA=({block:e,contentBlocks:i,isFirstSection:o,isLastImageSection:a})=>{let r=(0,n.useRef)(null),l=ts(r);return(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(tI,{id:e.id,"aria-hidden":"true"}),(0,t.jsx)(tN,{ref:r,$height:l,children:(0,t.jsx)(tB,{children:(0,t.jsx)(eN.default,{columns:24,extraStyles:tf,isContained:!1,group2:{columns:12},children:(0,t.jsxs)(t.Fragment,{children:[e.left.length>0&&(0,t.jsx)(eB.default,{colStart:1,colSpan:24,extraStyles:tw,rowStart:1,group3:{colStart:1,colSpan:24,rowStart:1},group2:{colStart:1,colSpan:12,rowStart:1},children:(0,t.jsx)(tL,{$isFirstSection:o??!1,$isLastImageSection:a??!1,children:e.left.map((e,t)=>tF(e,i,`${e.type}-${t}`))})},"left"),(0,t.jsx)(eB.default,{colStart:e.left.length?17:13,colSpan:e.left.length?8:12,extraStyles:e.left.length?tv:void 0,rowStart:1,group3:{colStart:1,colSpan:24,rowStart:e.left.length?2:1},group2:{colStart:1,colSpan:12,rowStart:e.left.length?2:1},children:(0,t.jsx)(tM,{$hasImage:e.left.length>0,children:e.right.map((e,t)=>tF(e,i,`${e.type}-${t}`))})},"right")]})})})})]})},tH=({slotNumber:e,layout:i})=>{let o=(0,n.useRef)(null),a=ts(o);return(0,t.jsx)(tS,{ref:o,$height:a,children:(0,t.jsx)(eb.default,{type:`mid_${e}`,layout:i})})},tU=({blocks:e,layout:i,isArticleSponsored:o=!1,adPacing:a})=>{let r=(0,ef.default)(),l=(0,n.useMemo)(()=>({...r,byline:eT,image:tD}),[r]),[s,d]=(0,n.useState)(!1),c=e.findIndex(e=>"headline"===e.type),p=e.findIndex(e=>"image"===e.type),u=p>=0?e[p]:void 0,g=c>=0&&tE(e[c])||void 0,h=(0,n.useMemo)(()=>{var t;let n,i,o,a,r,l,s,d=u&&c>=0?new Set([p,c]):u?new Set([p]):new Set;return t=e.filter((e,t)=>!d.has(t)),i=[],o=new Map,a=[],r=[],l=0,s=()=>{var e,t;let r,s;if(!n)return;let d=n[0],c=d.model||{},p=tE(d)||`Section ${l+1}`,u=(e=c.jumpLinkLabel||p,t=l,r=e.toLowerCase().trim().replace(/[^a-z0-9]+/g,"-").replace(/^-|-$/g,"")||`section-${t+1}`,s=o.get(r)||0,o.set(r,s+1),s?`${r}-${s+1}`:r);i.push({type:"section",id:u,label:p,left:a,right:n.filter(e=>"image"!==e.type)}),l+=1,n=void 0,a=[]},t.forEach(e=>{"subheadline"===e.type?(s(),n=[e],a=r,r=[]):"image"===e.type?(s(),r.push(e)):n?n.push(e):i.push({type:"standalone",block:e})}),n?a.push(...r):r.forEach(e=>i.push({type:"standalone",block:e})),s(),i},[e,c,p,u]),m=h.findIndex(e=>"section"===e.type),f=h.filter(e=>"section"===e.type),y=f.filter(({left:e})=>e.length>0).pop(),x=f.length>0&&m>0?h.slice(0,m):[],b=x.filter(tR).map(({block:e})=>e),S=x.filter(e=>!tR(e)),w=Math.floor(f.length/3),v=g||"On this page";return(0,n.useEffect)(()=>{a?.onMidSlotCount(w)},[a,w]),(0,t.jsxs)(tg,{children:[u&&(0,t.jsx)(eQ,{image:u,title:g,bodyIntroBlocks:b,contentBlocks:l,isArticleSponsored:o}),s&&(0,t.jsx)(th,{"aria-hidden":"true"}),S.length>0&&(0,t.jsx)(tx,{children:(0,t.jsx)(eN.default,{columns:24,extraStyles:tm,isContained:!1,children:(0,t.jsx)(eB.default,{colStart:1,colSpan:24,rowStart:1,children:S.map((e,n)=>(0,t.jsx)(tO,{block:e,contentBlocks:l,isIntroBlock:!0},`intro-${n}`))})})}),(0,t.jsx)(eN.default,{columns:24,extraStyles:tm,isContained:!1,children:f.length?[(0,t.jsx)(eB.default,{colStart:1,colSpan:5,rowStart:1,group3:{colStart:1,colSpan:8,rowStart:1},group2:{colStart:1,colSpan:12,rowStart:1},children:(0,t.jsx)(tr,{isMenuOpen:s,onMenuOpenChange:d,sections:f,title:v,isArticleSponsored:o})},"menu"),(0,t.jsx)(eB.default,{colStart:1,colSpan:24,rowStart:1,children:f.map((e,o)=>(0,t.jsxs)(n.Fragment,{children:[(0,t.jsx)(tO,{block:e,contentBlocks:l,isFirstSection:0===o,isLastImageSection:e===y}),(o+1)%3==0&&(0,t.jsx)(tH,{slotNumber:(o+1)/3,layout:i},`ad-${(o+1)/3}`)]},e.id))},"content")]:(0,t.jsx)(eB.default,{colStart:1,colSpan:24,rowStart:1,children:h.map((e,n)=>(0,t.jsx)(tO,{block:e,contentBlocks:l},`block-${n}`))},"content")})]})};var tz=e.i(664668);let tY=()=>(0,t.jsx)(eI.default,{marginTop:32,marginBottom:32,children:(0,t.jsx)(eN.default,{columns:12,children:(0,t.jsx)(eB.default,{colStart:1,colSpan:12,children:(0,t.jsx)(tz.default,{})})})}),tG=()=>(0,t.jsx)(eI.default,{marginTop:32,marginBottom:32,children:(0,t.jsx)(eN.default,{shouldSkip:!0,group2:{columns:12,shouldSkip:!1},children:(0,t.jsx)(eB.default,{shouldHide:!0,group2:{colStart:1,colSpan:12,shouldHide:!1},children:(0,t.jsx)(tz.default,{})})})}),tV=(0,eK.forwardLayout)((e,n)=>{switch(n){case"single-column":return(0,t.jsx)(tY,{});case"double-column":return(0,t.jsx)(tG,{})}});var tW=e.i(808907);let tq=({sectionProps:e,index:n,caller:i})=>{let{data:o,isLoading:a}=(0,tW.useMparticleRecommendations)(i),r=o.content.length?o:e,l=o?.content.length?"mparticle recommendation":"";return a?null:(0,t.jsx)(ee,{sectionProps:r,index:n,analyticsGroupNameOverride:l})};var tX=e.i(60119),tQ=e.i(222009);let tK=eu.default.div.withConfig({displayName:"ReadingProgressBar.styles__ProgressBarContainerStyled",componentId:"sc-af33c9fd-0"})`
  position: fixed;
  top: ${({$top:e})=>e}px;
  left: 0;
  right: 0;
  height: 4px;
  ${(0,tQ.applyZIndex)("level5")};
  pointer-events: none;
`,tJ=eu.default.div.withConfig({displayName:"ReadingProgressBar.styles__ProgressBarFillStyled",componentId:"sc-af33c9fd-1"})`
  ${({theme:e,$progress:t})=>eu.css`
    height: 100%;
    width: ${t}%;
    background-color: ${e.playExperience.progressBar.progressIndicator.value};
    transition: width 0.15s ease-out;
    will-change: width;
  `};
`,tZ=({articleRef:e,defaultTop:i=0,defaultProgress:o=0})=>{let{progress:a,headerBottom:r}=((e,t=0,i=0)=>{let[o,a]=(0,n.useState)({progress:i,headerBottom:t}),r=(0,n.useRef)(i),l=(0,n.useRef)(t);return(0,n.useEffect)(()=>{let t=document.querySelector("header"),n=()=>{let n=e.current;if(!n)return;let i=n.offsetTop,o=n.offsetHeight,s=Math.min(100,Math.max(0,(window.scrollY+window.innerHeight-i)/o*100)),d=t?t.getBoundingClientRect().bottom:0,c=Math.abs(s-r.current)>.5,p=Math.abs(d-l.current)>.5;(c||p)&&(r.current=s,l.current=d,a({progress:s,headerBottom:d}))},i=(0,W.default)(n,50,{leading:!0,trailing:!0});return window.addEventListener("scroll",i,{passive:!0}),n(),()=>{window.removeEventListener("scroll",i),i.cancel()}},[e]),o})(e,i,o);return(0,t.jsx)(tK,{$top:r,role:"progressbar","aria-valuenow":Math.round(a),"aria-valuemin":0,"aria-valuemax":100,children:(0,t.jsx)(tJ,{$progress:a})})};var t0=e.i(895270);let t1=({children:e,dataComponent:n})=>(0,t.jsx)(eI.default,{marginTop:32,marginBottom:32,group2:{marginTop:24,marginBottom:24},dataComponent:n,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:6,colSpan:14,group5:{colStart:4,colSpan:18},group4:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:e})})}),t2=({children:e,dataComponent:n})=>(0,t.jsx)(eI.default,{marginTop:32,marginBottom:32,group2:{marginTop:24,marginBottom:24},dataComponent:n,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:6,colSpan:12,group5:{colStart:4,colSpan:13},group4:{colStart:1,colSpan:14},group3:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:e})})}),t4=(0,eK.forwardLayout)((e,n)=>{let i=(0,t0.useDarkMode)();return(0,t.jsx)("single-column"===n?t1:t2,{dataComponent:"tag-list-block",children:(0,t.jsx)(A.default,{...e,isDarkTheme:i})})});var t3=e.i(714047),t6=e.i(53083),t8=e.i(950489),t5=e.i(957977),t9=e.i(784421),t7=e.i(508745),ne=e.i(315529);let nt={"vdj-embed":e.i(767768).default,aresTelescope:t7.default,callout:x.default,embed:a.Embed,fragment:ne.default,group:S.default,headline:v.default,idt2:t3.default,image:e0,include:a.Include,links:$.default,listItem:t8.default,orderedList:j.default,paragraph:t5.default,quote:T.default,renditions:t9.default,social:N.default,subByline:h.default,subheadline:v.default,text:B.default,unorderedList:j.default,urlLink:t6.default,video:({model:e,type:n})=>{let i=e.blocks.find(e=>"caption"===e.type),o=(0,l.useFeatureFlag)("vertical-video-in-articles")?(0,eJ.getHoldingImageOrientation)(e.blocks):"landscape";return(0,t.jsx)(eP,{"data-travelling-actions-obscures":"true",children:(0,t.jsxs)(eZ,{orientation:o,children:[(0,t.jsx)(H.default,{model:e,type:n,playerOrientation:o}),i&&(0,t.jsx)(D.default,{model:i.model,type:i.type})]})})}};var nn=e.i(817668);let ni=(e,t)=>{let n=e.find(e=>"alaska"===e.type);n&&(t>0?n.adBlock={type:"advertisement",model:{adType:nn.AdType.horizontal},incrementedType:`mid_${t+1}`}:delete n.adBlock)};var no=e.i(901414);let na="travelling_save_share_buttons";function nr({articleRootRef:e,articleEndRef:t}){let{activateExperiment:i}=(0,tX.useServersideOptimizelyContext)(),{experiments:o}=(0,c.usePageData)(),a=o&&o[na],[r]=(0,no.useBreakpoints)("articles"),l=["group1","group2"].includes(r),s=(0,n.useRef)(!1);(0,n.useEffect)(()=>{s.current||"not-set"!==r&&(s.current=!0,a&&l&&(console.log(`[travelling-buttons] activating "${na}" (variant="${a}", breakpoint="${r}")`),i(na)))},[a,l,r]);let d="treatment"===a&&l,p=function({enabled:e,rootRef:t,sentinelRef:i}){let[o,a]=(0,n.useState)(!0),[r,l]=(0,n.useState)(!0),s=(0,n.useRef)(new Set);return(0,n.useEffect)(()=>{if(!e||"u"<typeof IntersectionObserver)return;let t=i.current;if(!t)return;let n=new IntersectionObserver(([e])=>{let t=e.rootBounds?.height??window.innerHeight;a(e.boundingClientRect.top>t)},{rootMargin:"0px 0px -96px 0px",threshold:0});return n.observe(t),()=>n.disconnect()},[e,i]),(0,n.useEffect)(()=>{if(!e||"u"<typeof IntersectionObserver)return;let n=t.current;if(!n)return;let i=s.current,o=new IntersectionObserver(e=>{let t=!1;e.forEach(e=>{let n=i.has(e.target);e.isIntersecting&&!n?(i.add(e.target),t=!0):!e.isIntersecting&&n&&(i.delete(e.target),t=!0)}),t&&l(i.size>0)},{threshold:0}),a=()=>{n.querySelectorAll("[data-article-page-buttons]").forEach(e=>o.observe(e))};a();let r="u">typeof MutationObserver?new MutationObserver(a):null;return r?.observe(n,{childList:!0,subtree:!0}),()=>{o.disconnect(),r?.disconnect(),i.clear()}},[e,t]),e&&o&&!r}({enabled:d,rootRef:e,sentinelRef:t});return{show:d,isVisible:p}}function nl(){let[e]=(0,no.useBreakpoints)("articles");return["group1","group2","group3"].includes(e)||"not-set"===e?"single-column":"double-column"}let ns="reading_progress_bar",nd=["features_page_aa_validation",ns],nc=eu.default.div.withConfig({displayName:"SportPage.styles__SportHeadlineStyled",componentId:"sc-3f761263-0"})`
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-column: span 3;
    `,"group5","group6")}

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      margin-inline: 16px;
    `,"group1","group2")}
`,np=eu.default.div.withConfig({displayName:"SportPage.styles__MainContentStyled",componentId:"sc-3f761263-1"})`
  > * {
    max-width: 100%;
  }
`,nu=({topics:e})=>e.length?(0,t.jsx)(M.ContainerStyled,{"data-component":"tags",$type:"withoutMargin",$marginTop:["m","m","l","l","l","l"],$marginBottom:["m","m","l","l","l","l"],children:(0,t.jsx)(A.default,{"data-testid":"tagList",topics:e})}):null,ng={headline:[e=>(0,t.jsx)(nc,{children:(0,t.jsx)(v.default,{...e})}),"headline-block",{$type:"wide",$marginTop:["m","m","l","l","l","l"],$marginBottom:["s","s","m","m","m","m"]},{$columns:[1,1,1,1,4,4]}],byline:[h.default,"byline-block",f,y],callout:[x.default,"callout-block",b],image:[z,"image-block"],include:[a.Include,"include-block",I.socialContainerProps],orderedList:[j.default,"ordered-list-block",k],social:[N.default,"social-block",I.socialContainerProps],subheadline:[v.default,"subheadline-block",{$type:"withoutMargin",$marginTop:["m","m","l","l","l","l"],$marginBottom:["s","s","m","m","m","m"]}],subByline:[h.default,"subByline-block",f,y],text:[B.default,"text-block",{$type:"withoutMargin",$marginBottom:["s","s","s","s","s","s"]}],quote:[T.default,"quote-block",_],unorderedList:[j.default,"unordered-list-block",k],video:[Y,"video-block"]};var nh=e.i(913777),nm=e.i(615557),nf=e.i(867639),ny=e.i(879677),nx=e.i(241271),nb=e.i(868783),nS=e.i(343469),nw=e.i(746857),nv=e.i(240911);let n$={type:"hawaii",content:[]},nC="watchedVideos",nk=function(e){let[t,i]=(0,n.useState)([]),{query:o}=(0,nw.useAppRouter)(),{slug:a}=o,{content:r,...l}=e.find(({type:e})=>"hawaii"===e)??n$,s=[...r.filter(({href:e})=>!t.includes(e)),...r.filter(({href:e})=>t.includes(e))],d=!!t.length;return(0,n.useEffect)(()=>{let e=(0,nv.getStringFromSlug)(a,!0),t=[...JSON.parse(sessionStorage.getItem(nC)??"[]").filter(t=>e!==t),e].slice(-5);i(()=>(sessionStorage.setItem(nC,JSON.stringify(t)),t))},[a]),{isLoading:!d,data:{...l,content:s}}};var nj=e.i(124436),nj=nj,n_=e.i(184874),nT=e.i(483481),nI=e.i(968279);let nN=(0,nb.withCMSFallback)(({topics:e,contents:n,collections:i=[]})=>{let o=ei(),a=(0,d.useCurrentSlug)(),r=(0,nv.getStringFromSlug)(a),{isLoading:l,data:s}=nk(i),{content:c,title:p=""}=s,[{href:u=null}={}]=c,g=i.find(({type:e})=>"texas"===e),h=(0,ny.default)(g?.content,[]),m=(0,ny.default)(g?.title,""),f=h.filter(e=>!e.href.includes(r)),y=c.filter(e=>!e.href.includes(r)),x=n.find(e=>e?.type==="video"),b=x&&(0,n_.getNestedValue)(x,"mediaMetadata","versions"),S=b?.[0]?.versionId;return(0,nS.useUpNextVideo)(!l,u),(0,t.jsx)(nI.VideoDetailsPageBGLayer,{children:(0,t.jsxs)(nI.VideoDetailsPageContainer,{"data-testid":"video-page-container",children:[(0,t.jsxs)(nI.VideoSectionGridStyled,{$columns:[1,1,1,1,1,1],$rows:[1,1,1,1,"auto","auto"],$gridGap:["16px","16px","16px","16px","12px","12px"],$height:[1,1,1,1,1,1],$width:[1,1,1,1,1,1],$left:[1,1,1,1,1,1],$top:[1,1,1,1,1,1],children:[(0,t.jsx)(nj.default,{value:u,children:(0,t.jsx)(nI.CardStyled,{"data-testid":"video-page-video-section",children:(0,et.renderComponents)(n,o)})}),(0,t.jsx)(nT.TagsAndShare,{titleToShare:p,topics:e,versionId:S}),!l&&!!c.length&&(0,t.jsx)(nx.default,{title:(0,nf.default)(p),content:y,withMainCard:!1})]}),!!f.length&&(0,t.jsx)(J.default,{sectionNumber:1,type:"texas",content:f,title:m,isInverse:!0})]})})},({topics:e,slug:n=[],contents:i,collections:o=[]})=>{let a=ei(),r=(0,nv.getStringFromSlug)(n),{content:l,title:s=""}=o.find(({type:e})=>"hawaii"===e)||{type:"hawaii",content:[]},d=o.find(({type:e})=>"texas"===e),c=(0,ny.default)(d?.content,[]),p=(0,ny.default)(d?.title,""),u=c.filter(e=>!e.href.includes(r));return(0,t.jsx)(nI.VideoDetailsPageBGLayer,{children:(0,t.jsxs)(nI.VideoDetailsPageContainer,{"data-testid":"video-page-container",children:[(0,t.jsxs)(nI.VideoSectionGridStyled,{$columns:[1,1,1,1,1,1],$rows:[1,1,1,1,"auto","auto"],$gridGap:["16px","16px","16px","16px","12px","12px"],$height:[1,1,1,1,1,1],$width:[1,1,1,1,1,1],$left:[1,1,1,1,1,1],$top:[1,1,1,1,1,1],children:[(0,t.jsx)(nI.CardStyled,{"data-testid":"video-page-video-section",children:(0,et.renderComponents)(i,a)}),(0,t.jsx)(nT.TagsAndShare,{titleToShare:s,topics:e}),!!l.length&&(0,t.jsx)(nx.default,{title:(0,nf.default)(s),content:l,withMainCard:!1})]}),!!u.length&&(0,t.jsx)(J.default,{sectionNumber:1,type:"texas",content:u,title:p,isInverse:!0})]})})}),nB={[i.ContentSubtype.Episode]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.Brand]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.Series]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.ClipsNews]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.ClipsSport]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.ClipsNewsNoRights]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.ClipsSportNoRights]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.Features]:[({topics:e=[],contents:i,onwardJourney:o=[],collection:a=[]})=>{let r=(0,n.useRef)(null),s=(0,n.useRef)(null),d=(0,n.useRef)(null),p=nl(),[u,g]=(0,n.useState)(0),h=(0,n.useCallback)(e=>g(e),[]),{experiments:m,allowMparticle:f=!0}=(0,c.usePageData)(),y=(0,l.useFeatureFlag)("mparticle-features-alaska")&&f,x=(0,l.useFeatureFlag)("mparticle-features-oklahoma")&&f,{account:{hasPersonalizedContentConsent:b}}=(0,q.useConsent)(),{activateExperiment:S}=(0,tX.useServersideOptimizelyContext)();eo(r),ni(o,u),(0,n.useEffect)(()=>{nd.forEach(e=>{m?.[e]&&S(e)})},[S,m]);let w=a.some(({title:e})=>e.toLowerCase().includes("layout-listicle"));(0,n.useEffect)(()=>{w&&window.dotcom.cmd.push(()=>{window.dotcom.ads.setLazyLoadMargin?.(Math.floor(2*window.innerHeight))})},[]);let v=a.some(({title:e})=>e.toLowerCase().includes("sponsorship")),$=m?.[ns]==="treatment",{show:C,isVisible:k}=nr({articleRootRef:s,articleEndRef:d});return(0,t.jsxs)(ef.ContentBlockProvider,{value:nt,children:[C&&(0,t.jsx)(em,{isVisible:k}),$&&(0,t.jsx)(tZ,{articleRef:s,defaultTop:ex.HEADER_DEFAULT_HEIGHT,defaultProgress:5}),(0,t.jsx)(L.default,{type:"top",deferRequest:!0,showPlaceholder:!0,forwardedAdRef:r}),(0,t.jsxs)("article",{ref:s,children:[w?(0,t.jsx)(tU,{layout:p,blocks:i,isArticleSponsored:v,adPacing:{onMidSlotCount:h}}):(0,t.jsx)(er.default,{layout:p,blocks:i,pageType:ey.PAGE_TYPES_CONSTANTS.FEATURES_ARTICLE,isSponsored:v,adPacing:{onMidSlotCount:h}}),!!e.length&&(0,t.jsx)(t4,{topics:e,layout:"double-column"}),(0,t.jsx)("div",{ref:d})]}),x&&b&&(0,t.jsx)(tV,{layout:p}),o.map((e,i)=>{let o="alaska"===e.type&&y&&b;return(0,t.jsxs)(n.Fragment,{children:[o?(0,t.jsx)(tq,{sectionProps:e,index:i,caller:"alaska-onward-journey"}):(0,t.jsx)(ee,{sectionProps:e,index:i}),0===i&&(0,t.jsx)(Q,{isNewsArticle:!1})]},i)})]})},{}],[i.ContentSubtype.News]:[({topics:e=[],contents:i,onwardJourney:o=[]})=>{let a=(0,n.useRef)(null),r=nl(),s=(0,l.useFeatureFlag)("mparticle-news-alaska"),d=(0,l.useFeatureFlag)("mparticle-news-ohio"),c=(0,l.useFeatureFlag)("mparticle-news-oklahoma"),{account:{hasPersonalizedContentConsent:p}}=(0,q.useConsent)(),u=(0,n.useRef)(null),g=(0,n.useRef)(null),[h,m]=(0,n.useState)(0),f=(0,n.useCallback)(e=>m(e),[]);ni(o,h),eo(a);let{show:y,isVisible:x}=nr({articleRootRef:u,articleEndRef:g});return(0,t.jsxs)(ef.ContentBlockProvider,{value:nt,children:[y&&(0,t.jsx)(em,{isVisible:x}),(0,t.jsx)(L.default,{type:"top",deferRequest:!0,showPlaceholder:!0,forwardedAdRef:a}),(0,t.jsxs)("article",{ref:u,children:[(0,t.jsx)(er.default,{layout:r,blocks:i,pageType:ey.PAGE_TYPES_CONSTANTS.NEWS_ARTICLE,adPacing:{onMidSlotCount:f}}),!!e.length&&(0,t.jsx)(t4,{topics:e,layout:"double-column"}),(0,t.jsx)("div",{ref:g})]}),c&&p&&(0,t.jsx)(tV,{layout:r}),o.map((e,i)=>{let o="ohio"===e.type&&d&&p,a="alaska"===e.type&&s&&p,r="ohio"===e.type?"ohio-onward-journey":"alaska-onward-journey";return(0,t.jsxs)(n.Fragment,{children:[o||a?(0,t.jsx)(tq,{sectionProps:e,index:i,caller:r}):(0,t.jsx)(ee,{sectionProps:e,index:i}),0===i&&(0,t.jsx)(Q,{isNewsArticle:!0})]},i)})]})},{}],[i.ContentSubtype.OPPM]:[()=>null,{}],[i.ContentSubtype.Radio]:[el,G],[i.ContentSubtype.Reels]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.Sport]:[({contents:e,topics:n=[],headerContents:i=[],onwardJourney:o=[]})=>{let a=(0,X.useIsAdsServiceEnabled)(),r=ei();return(0,t.jsxs)(t.Fragment,{children:[a&&(0,t.jsx)(L.default,{type:"leaderboard"}),(0,et.renderComponents)(i,r),(0,t.jsx)(M.ContainerStyled,{$type:"wide",children:(0,t.jsx)(nh.GridStyled,{$columns:[1,1,1,1,"minmax(0, 1fr) 315px","minmax(0, 1fr) 300px"],$gridGap:["40px","40px","64px","64px","98px","122px"],$margin:["16px","16px",void 0,void 0,void 0,void 0],children:(0,t.jsxs)(np,{children:[(0,et.renderComponents)(e,r),(0,t.jsx)(nu,{topics:n})]})})}),o.map((e,n)=>(0,t.jsx)(J.default,{sectionNumber:n,...e,title:"ohio"===e.type?"Related":"More",titleAsHeadingTag:!1},n))]})},ng],[i.ContentSubtype.Trailer]:[()=>null,{}],[i.ContentSubtype.Podcasts]:[el,G],[i.ContentSubtype.VerticalReels]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.VerticalClipsNews]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.VerticalClipsSport]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.VerticalClipsNewsNoRights]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.VerticalClipsSportNoRights]:[nN,nm.COMPONENT_DICTIONARY],[i.ContentSubtype.Video]:[nN,nm.COMPONENT_DICTIONARY]},nL=({subtype:e,data:n})=>{let[i,o]=nB[e];return(0,t.jsx)(g,{value:o,children:(0,t.jsx)(i,{...n})})},nM=()=>{let e=(0,d.useCurrentSlug)(),{subtype:n}=(0,c.usePageData)(),{data:i}=(0,o.default)(e);return(0,t.jsx)(nL,{data:i,subtype:n})};var nP=e.i(643616),nP=nP,nD=e.i(715380),nD=nD,nE=e.i(842679),nR=e.i(789799),nF=e.i(396141),nO=e.i(893409),nA=e.i(686764),nH=e.i(570549);let nU=eu.default.div.withConfig({displayName:"EpisodeDetails.styles__EpisodeHeadingAreaStyled",componentId:"sc-68b3a754-0"})`
  display: grid;
  grid-template-areas: 'series-heading' 'episode-heading';
  row-gap: 12px;
  margin-bottom: 24px;
`,nz=eu.default.h2.withConfig({displayName:"EpisodeDetails.styles__SeriesHeadingStyled",componentId:"sc-68b3a754-1"})`
  ${({theme:e})=>eu.css`
    grid-area: series-heading;
    ${(0,nH.applyTypography)(e.longFormVideo.secondaryTitle.default.bpLarge)};
    color: ${e.text.onInverseBG.default.value};

    ${(0,eg.applyStylesForBreakpoints)((0,nH.applyTypography)(e.longFormVideo.secondaryTitle.default.bpSmall),"group2")};
  `};
`,nY=eu.default.h1.withConfig({displayName:"EpisodeDetails.styles__EpisodeHeadingStyled",componentId:"sc-68b3a754-2"})`
  ${({theme:e})=>eu.css`
    grid-area: episode-heading;
    ${(0,nH.applyTypography)(e.longFormVideo.primaryTitle.default.bpLarge)};
    color: ${e.text.onInverseBG.default.value};

    ${(0,eg.applyStylesForBreakpoints)((0,nH.applyTypography)(e.longFormVideo.primaryTitle.default.bpSmall),"group2")};
  `};
`,nG=eu.default.span.withConfig({displayName:"EpisodeDetails.styles__EpisodePrefixHeadingStyled",componentId:"sc-68b3a754-3"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.longFormVideo.primarySubtitle.default.bpLarge)};
    color: ${e.text.onInverseBG.lowEmpasis.value};

    ${(0,eg.applyStylesForBreakpoints)((0,nH.applyTypography)(e.longFormVideo.primarySubtitle.default.bpSmall),"group2")};
  `};
`,nV=eu.default.div.withConfig({displayName:"EpisodeDetails.styles__ViewSeriesButtonStyled",componentId:"sc-68b3a754-4"})`
  ${({theme:e})=>eu.css`
    button {
      ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
      cursor: pointer;
    }
  `};

  margin-bottom: 32px;
  width: fit-content;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      width: 100%;

      button {
        width: 100%;
      }
    `,"group2")};
`,nW=eu.default.div.withConfig({displayName:"EpisodeDetails.styles__NextEpisodeButtonStyled",componentId:"sc-68b3a754-5"})`
  ${({theme:e})=>eu.css`
    button {
      ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
      cursor: pointer;

      &:hover {
        ${(0,nH.applyTypography)(e.textLink.large.linked.bpLarge)};
      }
    }
  `};

  margin-bottom: 32px;
  width: 100%;
  display: flex;
  justify-content: flex-end;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      justify-content: flex-start;
    `,"group3")};

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      justify-content: flex-end;
    `,"group2")};
`,nq=eu.default.p.withConfig({displayName:"EpisodeDetails.styles__EpisodeMetaStyled",componentId:"sc-68b3a754-6"})`
  ${({theme:e,$hasContentWarning:t})=>eu.css`
    ${(0,nH.applyTypography)(e.metaData.large)};
    color: ${e.text.onInverseBG.lowEmpasis.value};
    display: flex;
    column-gap: 18px;
    margin-bottom: ${t?"4px":"24px"};
  `};
`,nX=eu.default.span.withConfig({displayName:"EpisodeDetails.styles__EpisodeMetaItemStyled",componentId:"sc-68b3a754-7"})`
  position: relative;

  &:not(:last-child)::after {
    content: '•';
    position: absolute;
    right: -11px;
  }
`,nQ=eu.default.p.withConfig({displayName:"EpisodeDetails.styles__EpisodeDescriptionStyled",componentId:"sc-68b3a754-8"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.bodyCopy.default.bpSmall)};
    color: ${e.text.onInverseBG.default.value};
  `};

  margin-bottom: 16px;
`;eu.default.p.withConfig({displayName:"EpisodeDetails.styles__ContentWarningStyled",componentId:"sc-68b3a754-9"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.metaData.large)};
    color: ${e.text.onInverseBG.lowEmpasis.value};
    margin-bottom: 24px;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 12px 0;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        padding: 12px 16px;
      `,"group2")};

    svg {
      width: 16px;
      height: 16px;
    }
  `};
`;let nK=({mediaMetadataModel:e,series:n})=>{let{prefix:i=""}=e;return(0,t.jsxs)(nU,{children:[(0,t.jsxs)(nY,{children:[!!i&&(0,t.jsxs)(nG,{children:[e.prefix," "]}),e.title]}),(0,t.jsx)(nz,{children:n.title})]})},nJ=({series:e,mediaMetadataModel:n,nextEpisode:i})=>{let o=n.versions[0]?.durationFormatted,a=n.versions[0]?.warning,r=[n.releaseDate,o,n.rating];return(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(nV,{children:(0,t.jsx)(nA.default,{condition:!!e.path,wrapper:n=>(0,t.jsx)(nO.default,{href:e.path,children:n}),children:(0,t.jsx)(es.default,{tabIndex:-1,text:"View series",icon:"common:stack",alt:"View series",type:"ghost",size:"small",isInverse:!0})})}),(0,t.jsx)(nq,{$hasContentWarning:!!a,children:r.map((e,n)=>(0,t.jsx)(nX,{children:e},n))}),(0,t.jsx)(nQ,{children:n.synopses.medium}),i?.path&&(0,t.jsx)(nW,{children:(0,t.jsx)(nA.default,{condition:!!i.path,wrapper:e=>(0,t.jsx)(nO.default,{href:i.path,children:e}),children:(0,t.jsx)(es.default,{tabIndex:-1,text:"Next episode",icon:"playback-avkx:play",alt:"Watch next episode",type:"unboxed-share",size:"small",isInverse:!0})})})]})},nZ=(0,eK.forwardLayout)(e=>(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(eB.default,{colStart:6,colSpan:11,group5:{colStart:4,colSpan:15},group3:{colStart:1,colSpan:21},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(nK,{...e})}),(0,t.jsx)(eB.default,{colStart:6,colSpan:14,group5:{colStart:4,colSpan:18},group3:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(nJ,{...e})})]}));var n0=e.i(958678),n1=e.i(752108),n2=e.i(227162),n4=e.i(395497);let n3=e=>{let n=n2.appConfig.getValue(n4.ConfigSettings.SiteUrl)||"localhost",{query:i}=(0,nw.useAppRouter)(),{slug:o}=i,a=`${n}${(0,nv.getStringFromSlug)(o,!0)}`,{prefix:r="",uploadDate:l,...s}=e,[,d="1",c="1"]=r.match(/S(\d+)E(\d+)/)??[],p=parseInt(d,10),u=parseInt(c,10),g=new Date(l),h=function(e){let{name:t,seriesName:n,seasonNumber:i=1,episodeNumber:o=1,description:a,thumbnailUrl:r,datePublished:l,url:s,duration:d}=e;return{"@context":"https://schema.org","@type":"TVEpisode",name:t,partOfSeason:{"@type":"TVSeason",name:`Series ${i}`},partOfSeries:{"@type":"TVSeries",name:n},episodeNumber:o,description:a,...r?{thumbnailUrl:r}:{},datePublished:l,url:s,duration:d,isAccessibleForFree:!1}}({seasonNumber:p,episodeNumber:u,datePublished:isNaN(g.getTime())?void 0:g.toISOString().slice(0,10),url:a,...s});return(0,t.jsx)(n1.default,{children:(0,t.jsx)(n0.default,{children:(0,t.jsx)("script",{type:"application/ld+json",dangerouslySetInnerHTML:{__html:JSON.stringify(h)},id:"tv-episode-schema"})})})};var n6=e.i(745853),n8=e.i(449492),n5=e.i(275349);let n9=(0,eK.forwardLayout)(({player:e,details:i,isPlayClicked:o})=>{let[a,r]=(0,n.useState)("level3"),l={default:o?24:-170,group5:o?24:-110,group4:o?24:-12,group3:o?24:-25,group2:16};return(0,n5.useBackdropObserver)(e=>r(e?"level2":"level3")),(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(eI.default,{as:"section",testId:"video-episode-player-container",marginBottom:l.default,group5:{marginBottom:l.group5},group4:{marginBottom:l.group4},group3:{marginBottom:l.group3},group2:{marginBottom:l.group2},group1:{marginBottom:l.group2},inlineStyles:{transition:"margin-block-end 0.8s cubic-bezier(0.4, 0, 0.2, 1)"},children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},isContained:!1,children:(0,t.jsx)(eB.default,{colStart:1,colSpan:24,group2:{colStart:1,colSpan:12},children:e})})}),(0,t.jsx)(eI.default,{as:"section",withBackground:!1,zIndex:a,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},isContained:!0,children:i})})]})}),n7=eu.default.article.withConfig({displayName:"VideoEpisodePage.styles__VideoEpisodePageStyled",componentId:"sc-c14e420-0"})`
  ${({theme:e})=>eu.css`
    background-color: ${e.container.onInverseBG2.value};
  `};
`,ie=e=>{let i,{durationInSeconds:o,mediaMetadataModel:a}=(i=e.blocks[0]?.model,{durationInSeconds:function(e){if("number"==typeof e)return e;if(e&&"string"==typeof e)try{let t=e.split(":");if(3===t.length){let e=parseInt(t[0],10),n=parseInt(t[1],10),i=parseFloat(t[2]);return 3600*e+60*n+Math.floor(i)}}catch{}return 0}(i?.versions[0]?.duration),mediaMetadataModel:i}),[r,l]=(0,n.useState)(!1),s=a.versions[0]?.durationISO8601,d=function(e,t=0){let[n]=(0,n6.useMediaProgress)([e]),i=Math.round(t*n8.EARLY_PROGRESS/100),o=Math.round(t*n8.LATE_PROGRESS/100),{offset:a=null}=n??{};return null!==a&&Number.isInteger(a)?0===a||a>=o?0:Math.max(a,i):null}(e.id,o);return(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(n3,{name:a.title,seriesName:e.series.title,description:a.synopses.medium,prefix:a.prefix,thumbnailUrl:(a?.imageUrl||"").replace("{recipe}","1024xn"),uploadDate:a.releaseDate,duration:s}),(0,t.jsx)(n7,{"data-testid":"video-episode-page",children:(0,t.jsx)(n9,{layout:"single-column",...e,isPlayClicked:r,player:(0,t.jsx)(nF.default,{mediaMetadataModel:a,onPlayClick:()=>{l(!0)},onEnded:()=>{l(!1)},startTime:d}),details:(0,t.jsx)(nZ,{layout:"single-column",series:e.series,mediaMetadataModel:a,nextEpisode:e.nextEpisode})})})]})},it=({contents:e})=>{let{model:n}=e.find(({type:e})=>"docs-episode"===e)||{};return n?(0,t.jsx)(ie,{...n}):null};var ii=e.i(588207),io=e.i(575299);function ia(e,t){let[n]=e.filter(({model:{blocks:{type:e}}})=>e===t),{model:i}=n||{},{blocks:o}=i||{};return o||{}}let ir=eu.default.div.withConfig({displayName:"HeroImage.styles__HeroImageContainerStyled",componentId:"sc-a0293acd-0"})`
  ${({theme:e})=>eu.css`
    width: 100%;
    position: relative;

    img {
      aspect-ratio: 3 / 1;
      object-fit: cover;
    }

    &::after {
      content: '';
      position: absolute;
      bottom: 0;
      left: 0;
      width: 100%;
      height: 100%;
      background: linear-gradient(
        to bottom,
        ${e.container.onInverseBG2.value}00 80%,
        ${e.container.onInverseBG2.value}D9 90%,
        ${e.container.onInverseBG2.value} 100%
      );
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        img {
          aspect-ratio: 1 / 1;
          object-fit: cover;
        }
      `,"group2")}
  `}
`,il=eu.default.div.withConfig({displayName:"HeroImage.styles__HeroImageFallbackStyled",componentId:"sc-a0293acd-1"})`
  ${({theme:e})=>eu.css`
    width: 100%;
    position: relative;
    background-color: ${e.container.onInverseBG.value};
    aspect-ratio: 3 / 1;

    &::after {
      content: '';
      position: absolute;
      bottom: 0;
      left: 0;
      width: 100%;
      height: 100%;
      background: linear-gradient(
        to bottom,
        ${e.container.onInverseBG2.value}00 40%,
        ${e.container.onInverseBG2.value} 100%
      );
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        aspect-ratio: 1 / 1;
      `,"group2")}
  `}
`;eu.default.div.withConfig({displayName:"HeroImage.styles__TitleImageStyled",componentId:"sc-a0293acd-2"})`
  position: absolute;
  bottom: 26px;
`;let is=(0,eK.forwardLayout)(e=>{let{images:n,title:i,seasonNumber:o}=e,a=ia(n,"3:1-background"),r=ia(n,"1:1-square"),l=!a.src&&!r.src,s=`${i} Season ${o}`,d=`(min-width: ${eO.breakpoints.group2[1]+1}px)`,c=r.src||a.src||"";return(0,t.jsx)(eI.default,{children:l?(0,t.jsx)(il,{}):(0,t.jsx)(ir,{children:(0,t.jsx)(io.default,{sources:a.src?[{media:d,imageUrlTemplate:a.src,sizes:"100vw"}]:[],imageUrlTemplate:c,alt:s,isDefaultAspectRatio:!1,sizes:"100vw",loading:"eager",fetchPriority:"high"})})})});var id=e.i(468364),ic=e.i(94476);let ip=eu.default.div.withConfig({displayName:"TitleImage.styles__TitleImageStyled",componentId:"sc-a6ccda19-0"})`
  ${({theme:e})=>eu.css`
    position: relative;
    color: ${e.text.onInverseBG.default.value};

    ${(0,nH.applyTypography)(e.audio.brandTitle.large.bpLarge)};

    ${(0,eg.applyStylesForBreakpoints)((0,nH.applyTypography)(e.audio.brandTitle.large.bpSmall),"group2")};
  `};
`,iu=eu.default.div.withConfig({displayName:"TitleImage.styles__ImageWrapper",componentId:"sc-a6ccda19-1"})`
  display: block;

  ${({theme:e})=>(0,eg.applyStylesForBreakpoints)(eu.css`
        display: none;
      `,"group2")}
`,ig=(0,n.forwardRef)(({images:e,title:i,seasonNumber:o,onLoad:a,onError:r},l)=>{let{src:s}=ia(e,"3:1-logo"),[d,c]=(0,n.useState)(!s),p=`${i} Season ${o}`;return(0,t.jsx)(ip,{ref:l,children:d?i:(0,t.jsx)(iu,{children:(0,t.jsx)(ic.default,{onLoad:a,onError:()=>{c(!0),r?.()},imageUrlTemplate:s??"",alt:p})})})}),ih=(0,eK.forwardLayout)(e=>{let i=(0,n.useRef)(null),[o,a]=(0,n.useState)(0),r=()=>{let{current:e}=i;if(e){let{height:t}=e.getBoundingClientRect();a(t)}};return(0,id.useResizeObserver)(i,r,150),(0,t.jsx)(eI.default,{marginBottom:16,marginTop:-(26+o),withBackground:!1,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:1},children:(0,t.jsx)(eB.default,{colStart:3,colSpan:9,group5:{colStart:2,colSpan:10},group4:{colStart:2,colSpan:11},group3:{colStart:1,colSpan:13},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(ig,{ref:i,onLoad:r,onError:r,...e})})})})});var im=e.i(324951),iy=e.i(109072),ix=e.i(316908);let ib=eu.default.details.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownStyled",componentId:"sc-e5f755ae-0"})`
  position: relative;
  width: fit-content;
`,iS=eu.default.summary.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownSummaryStyled",componentId:"sc-e5f755ae-1"})`
  ${({theme:e})=>eu.css`
    background-color: ${e.dropDown.default.inverse.background.value};
    border: none;
    color: ${e.dropDown.default.inverse.content.value};
    padding: 8px 16px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    column-gap: 8px;

    ${(0,nH.applyTypography)(e.nav.topbar.level3.default)}

    ${(0,iy.addHoverState)(eu.css`
      background-color: ${e.dropDown.hover.inverse.background.value};
    `)}
  `};
`,iw=eu.default.ul.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownListStyled",componentId:"sc-e5f755ae-2"})`
  ${({theme:e,$isOpen:t,$isJsEnabled:n})=>eu.css`
    list-style: none;
    padding: 0;
    margin: 0;
    position: absolute;
    top: 100%;
    left: 0;
    background-color: ${e.dropDown.default.inverse.background.value};
    width: auto;
    max-width: 100%;
    right: 0;
    border: 1px solid ${e.dropDown.hover.inverse.background.value};
    max-height: calc(6 * 32px);
    overflow-y: auto;

    ${(function(e){let{thumbColor:t="black",thumbColorHover:n="gray",trackColor:i="transparent",width:o=10,height:a=10,borderRadius:r=4}=e;return eu.css`
    @supports (scrollbar-color: auto) {
      scrollbar-width: thin;
      scrollbar-color: ${t} ${i};
    }

    @supports selector(::-webkit-scrollbar) {
      &::-webkit-scrollbar {
        width: ${o}px;
        height: ${a}px;
        background: ${i};
      }

      &::-webkit-scrollbar-track {
        background: ${i};
      }

      &::-webkit-scrollbar-thumb {
        background: ${t};
        border-radius: ${r}px;
        border: 1px solid transparent;
        background-clip: padding-box;

        ${(0,iy.addHoverState)(eu.css`
          cursor: pointer;
          background: ${n};
        `)};
      }
    }
  `})({thumbColor:(0,ix.getHexWithTransparency)(e.dropDown.default.inverse.content.value,80),thumbColorHover:e.dropDown.default.inverse.content.value})};

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        position: fixed;
        width: 100vw;
        max-width: 100vw;
        max-height: 75vh;
        top: auto;
        bottom: 0;
        padding-block: 20px calc(20px + env(safe-area-inset-bottom));
        display: grid;
        row-gap: 16px;

        ${n&&eu.css`
          transition: transform 250ms ease-out;
          transform: ${t?"translateY(0)":"translateY(100vw)"};
        `};
      `,"group2")};
  `};
`,iv={type:"typography",value:{fontFamily:"BBC Reith Sans",fontWeight:"Regular",lineHeight:24,fontSize:20,letterSpacing:"0%",paragraphSpacing:0,paragraphIndent:"0px",textCase:"none",textDecoration:"none"}},i$=eu.default.li.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownListItemStyled",componentId:"sc-e5f755ae-3"})`
  ${({theme:e,$isSelected:t})=>eu.css`
    position: relative;
    padding: 8px 16px;
    color: ${e.dropDown.default.inverse.content.value};
    cursor: pointer;
    white-space: nowrap;

    ${(0,nH.applyTypography)(e.nav.topbar.level3.default)}

    ${(0,iy.addHoverState)(eu.css`
      background-color: ${e.dropDown.hover.inverse.background.value};
    `)}

    &:has(a:focus-visible) {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }

    a {
      outline: none;
      text-decoration: none;

      &::after {
        content: '';
        position: absolute;
        left: 0;
        bottom: 0;
        width: 100%;
        height: 100%;
      }
    }

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        color: ${t?e.product.defaultBG.value:e.text.onInverseBG.lowEmpasis.value};
        ${(0,nH.applyTypography)(iv)};
        width: fit-content;
        padding-inline: 8px;
        padding-block: 4px;
        margin-inline: 16px;
      `,"group2")};
  `};
`,iC=eu.default.div.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownCloseButtonContainerStyled",componentId:"sc-e5f755ae-4"})`
  ${({$isJsEnabled:e})=>eu.css`
    display: none;

    ${e&&(0,eg.applyStylesForBreakpoints)(eu.css`
        display: grid;
        position: sticky;
        top: 0;
        height: 1px;
        left: 32px;
        right: 32px;
        max-width: calc(100vw - 32px);
        margin-inline: 16px;
      `,"group2")};
  `};
`,ik=eu.default.li.withConfig({displayName:"SeriesDropdown.styles__SeriesDropdownCloseButtonStyled",componentId:"sc-e5f755ae-5"})`
  ${({theme:e})=>eu.css`
    display: none;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        display: grid;
        position: absolute;
        right: 0;
        top: 0;
        width: 32px;
        height: 32px;
        place-content: center;
        color: ${e.dropDown.default.inverse.content.value};
        background-color: ${e.dropDown.default.inverse.background.value};

        ${(0,iy.addHoverState)(eu.css`
          cursor: pointer;
          background-color: ${e.dropDown.hover.inverse.background.value};
        `)}
      `,"group2")};
  `};
`,ij=function(){let[e,t]=(0,n.useState)(!1);return(0,n.useEffect)(()=>{t(!0)},[]),e},i_=({items:e,selectedIndex:i,onClose:o,isOpen:a})=>{let r=ij(),l=(0,n.useRef)(null),s=({key:e,target:t})=>{let{current:n}=l;if(n){let i=Array.from(n.querySelectorAll("a"));switch(e){case"ArrowDown":{let e=(i.indexOf(t)+1)%i.length,n=i[e];return n&&n?.focus&&n.focus()}case"ArrowUp":{let e=(i.indexOf(t)-1+i.length)%i.length,n=i[e];return n&&n?.focus&&n.focus()}case"Home":{let[e]=i;return e&&e?.focus&&e.focus()}case"End":{let[e]=i.reverse();return e&&e?.focus&&e.focus()}}}};return(0,t.jsxs)(iw,{role:"menu",ref:l,onKeyDown:s,$isOpen:a,$isJsEnabled:r,children:[(0,t.jsx)(iC,{$isJsEnabled:r,children:(0,t.jsx)(ik,{role:"button",onClick:o,children:(0,t.jsx)(e4.default,{name:"actions:close",width:20,height:20})})}),e.map(({path:e,seriesNumber:n},o)=>(0,t.jsx)(i$,{id:`series-dropdown-option-${o}`,role:"menuitem",$isSelected:o===i,children:(0,t.jsx)(nO.default,{href:e,tabIndex:0,children:`Series ${n}`})},o))]})},iT=({items:e=[]})=>{let i=(0,n.useRef)(null),[o,a]=(0,n.useState)(!!(i.current&&i.current.open)),{query:r}=(0,nw.useAppRouter)(),{slug:l}=r,s=(0,nv.getStringFromSlug)(l),d=(0,ii.default)(e,["seriesNumber"]),c=d.findIndex(({path:e})=>e.includes(s)),p=c>=0?c:0,u=d[p],g=()=>i.current&&i.current.removeAttribute("open");return(0,im.useOutsideClicker)(i,g,"mousedown"),(0,t.jsxs)(ib,{ref:i,onToggle:()=>a(!!(i.current&&i.current.open)),onKeyDown:({key:e})=>"Escape"===e&&g(),children:[(0,t.jsxs)(iS,{"data-testid":"series-dropdown-button",children:[`Series ${u.seriesNumber}`,(0,t.jsx)(e4.default,{name:o?"arrows:arrow-up":"arrows:arrow-down"})]}),(0,t.jsx)(i_,{items:e,selectedIndex:p,isOpen:o,onClose:g})]})},iI=({items:e=[]})=>e.length>1?(0,t.jsx)(iT,{items:e}):null,iN=(0,eK.forwardLayout)(e=>(0,t.jsx)(eI.default,{marginTop:16,marginBottom:16,group2:{marginTop:0,marginBottom:16},withBackground:!1,zIndex:"level1",children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:3,colSpan:12,group5:{colStart:2,colSpan:15},group3:{colStart:1,colSpan:21},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(iI,{...e})})})})),iB=({images:e=[],uploadDate:n,...i})=>{let o=n2.appConfig.getValue(n4.ConfigSettings.SiteUrl)||"localhost",{query:a}=(0,nw.useAppRouter)(),{slug:r}=a,l=`${o}${(0,nv.getStringFromSlug)(r,!0)}`,[s]=e.filter(({model:{blocks:{type:e}}})=>"1:1-square"===e),d=(s?.model?.blocks?.src??"").replace("{recipe}","1024xn"),c=new Date(n),p=function(e){let{seriesTitle:t,seasonNumber:n,numberOfEpisodes:i,description:o,thumbnailUrl:a,datePublished:r,url:l}=e;return{"@context":"https://schema.org","@type":"TVSeason",name:`Series ${n}`,partOfSeries:{"@type":"TVSeries",name:t},seasonNumber:n,numberOfEpisodes:i,description:o,thumbnailUrl:a,datePublished:r,url:l,isAccessibleForFree:!1}}({thumbnailUrl:d,datePublished:isNaN(c.getTime())?void 0:c.toISOString().slice(0,10),url:l,...i});return(0,t.jsx)(n1.default,{children:(0,t.jsx)(n0.default,{children:(0,t.jsx)("script",{type:"application/ld+json",dangerouslySetInnerHTML:{__html:JSON.stringify(p)},id:"tv-season-schema"})})})},iL=(0,eK.forwardLayout)(e=>(0,t.jsx)(eI.default,{marginTop:32,marginBottom:120,group2:{marginTop:16},children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:3,colSpan:17,group5:{colStart:2,colSpan:22},group3:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(a.SeriesTabs,{...e})})})}));var iM=e.i(990983),iM=iM,iP=e.i(524431),iD=e.i(753423);let iE=eu.default.div.withConfig({displayName:"SeriesDescription.styles__SeriesDescriptionStyled",componentId:"sc-d4ebcc1b-0"})`
  display: grid;
  justify-items: start;
`,iR=eu.default.p.withConfig({displayName:"SeriesDescription.styles__SeriesDescriptionContentStyled",componentId:"sc-d4ebcc1b-1"})`
  ${({theme:e,$isExpanded:t})=>eu.css`
    color: ${e.text.onInverseBG.default.value};
    ${(0,nH.applyTypography)(e.longFormVideo.seriesDescription.bpLarge)};

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${!t&&eu.css`
          display: -webkit-box;
          -webkit-line-clamp: 2;
          -webkit-box-orient: vertical;
          overflow: hidden;
          text-overflow: ellipsis;
        `};

        ${(0,nH.applyTypography)(e.longFormVideo.seriesDescription.bpSmall)};
      `,"group2")};
  `};
`,iF=eu.default.button.withConfig({displayName:"SeriesDescription.styles__SeriesDescriptionButtonStyled",componentId:"sc-d4ebcc1b-2"})`
  ${({theme:e,$isVisible:t})=>eu.css`
    display: none;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        color: ${e.interactive5.onInverseBG.default.value};
        padding-block: 12px;
        display: ${t?"block":"none"};

        ${(0,iy.addHoverState)(eu.css`
          cursor: pointer;
          text-decoration: underline;
        `)};
        ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
      `,"group2")};
  `}
`,iO=({description:e,testId:i})=>{let o=(0,n.useRef)(null),[a,r]=(0,n.useState)(!1),l=a?"View less":"View more",s=function(e,t){let[i,o]=(0,n.useState)(!0);return(0,id.useResizeObserver)(e,()=>{let{current:n}=e;if(n){let e=n.scrollHeight>n.clientHeight;t||o(e)}},250),i}(o,a);return(0,t.jsxs)(iE,{"data-testid":i,children:[(0,t.jsx)(iR,{ref:o,$isExpanded:a,children:e}),(0,t.jsx)(iF,{onClick:()=>r(e=>!e),$isVisible:s,children:l})]})},iA=eu.default.div.withConfig({displayName:"SeriesTopComponent.styles__SeriesTopComponentStyled",componentId:"sc-e9ee723f-0"})`
  display: grid;
  row-gap: 24px;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      row-gap: 16px;
    `,"group2")};
`,iH=eu.default.div.withConfig({displayName:"SeriesTopComponent.styles__SeriesTopComponentInnerStyled",componentId:"sc-e9ee723f-1"})`
  display: grid;
  row-gap: 16px;
`,iU=eu.default.div.withConfig({displayName:"SeriesTopComponent.styles__SeriesMetadataStyled",componentId:"sc-e9ee723f-2"})`
  ${({theme:e})=>eu.css`
    display: flex;
    column-gap: 18px;
    color: ${e.text.onInverseBG.default.value};
    ${(0,nH.applyTypography)(e.metaData.large)};
  `};
`,iz=eu.default.span.withConfig({displayName:"SeriesTopComponent.styles__SeriesMetadataItemStyled",componentId:"sc-e9ee723f-3"})`
  position: relative;

  &:not(:last-child)::after {
    content: '•';
    position: absolute;
    right: -12px;
  }
`,iY=({title:e,description:n,releaseYear:i,listOfEpisodes:o,rating:r,avProperties:l,contentTopic:s,trailer:d,contentId:c,contentUrl:p})=>{let u=(0,iD.usePopup)(),g=(0,iP.useLogMparticleEvent)(),{id:h,title:m}=d??{},f=o.length,y=(0,iM.default)(l);y.av_content_id=h,y.av_episode=m;let x={eventGrouping:"av_lfv_cta",eventProperties:{item_type:"trailer",...y,content_topic:s,item_name:"Watch trailer"}};return(0,t.jsxs)(iA,{children:[(0,t.jsxs)(iH,{children:[(0,t.jsxs)(iU,{children:[i&&(0,t.jsx)(iz,{children:i}),f>0&&(0,t.jsx)(iz,{children:`${f} ${f>1?"Episodes":"Episode"}`}),r&&(0,t.jsx)(iz,{children:r})]}),(0,t.jsx)(a.SeriesCtas,{title:e,episodes:o,onTrailerPlay:()=>{window.analytics.sendEvent(x),g("docs.trailer.select",{title:m,page:window.location.toString(),referrer:document.referrer,userAgent:navigator.userAgent}),u({variant:"trailer",popupProps:{trailer:d}})},isTrailerAvailable:!!d,avProperties:l,contentTopic:s,contentId:c,contentUrl:p})]}),(0,t.jsx)(iO,{description:n})]})},iG=(0,eK.forwardLayout)(e=>(0,t.jsx)(eI.default,{marginTop:16,marginBottom:32,group2:{marginTop:16,marginBottom:0},withBackground:!1,children:(0,t.jsx)(eN.default,{columns:24,group2:{columns:12},children:(0,t.jsx)(eB.default,{colStart:3,colSpan:12,group5:{colStart:2,colSpan:15},group3:{colStart:1,colSpan:21},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(iY,{...e})})})})),iV=eu.default.article.withConfig({displayName:"VideoSeriesPage.styles__VideoSeriesPageStyled",componentId:"sc-51a0aba6-0"})`
  ${({theme:e})=>eu.css`
    background-color: ${e.container.onInverseBG2.value};
    min-height: 90vh;
    overflow: auto;
  `};
`,iW=e=>{let{isSubscriptionAllowed:n}=(0,nR.useSubscriptionContext)(),o="single-column",{title:a,brand:r,description:l,rating:s,releaseYear:d,episodes:c,contributors:p,productionCompany:u,distributor:g,id:h,categories:m,trailer:f,seasonNumber:y,totalEpisodes:x,lastPublishedAt:b}=e,{listOfSeries:S,images:w,title:v}=r,{data:$}=c,C=l?.mediumDescription||l?.shortDescription||"",k=(0,ii.default)(S,"seriesNumber"),j={av_content_type:i.ContentType.LongFormVideo,av_content_id:h,av_show:v,av_show_season:String(y)},_=m.length?m.join(","):"";return(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(iB,{seasonNumber:y,seriesTitle:v,description:C,numberOfEpisodes:x,uploadDate:new Date(b).toISOString(),images:w}),(0,t.jsxs)(iV,{children:[(0,t.jsx)(is,{layout:o,images:w,title:v,seasonNumber:y}),(0,t.jsx)(ih,{layout:o,images:w,title:v,seasonNumber:y}),(0,t.jsx)(iN,{layout:o,items:k}),(0,t.jsx)(iG,{layout:o,title:a,description:C,rating:s,releaseYear:d,listOfEpisodes:$,avProperties:j,contentTopic:_,trailer:f,contentId:h,contentUrl:e.path}),(0,t.jsx)(iL,{layout:o,episodes:$,contributors:p,productionCompany:u,distributionCompany:g,isSubscriptionAllowed:n,seriesName:v,seasonNumber:y})]})]})},iq=({contents:e})=>{let{model:n}=e.find(({type:e})=>"docs-series"===e)||{};return n?(0,t.jsx)(iW,{...n}):null};var iX=e.i(474085),iQ=e.i(969900),iK=e.i(996847),iJ=e.i(788664),iZ=e.i(362132),i0=e.i(730943),i1=e.i(51086),i2=e.i(633430),i2=i2,i4=e.i(357391);let i3=eu.default.div.withConfig({displayName:"SearchResultPage.styles__SearchPageWrapperStyled",componentId:"sc-4ec22e4c-0"})`
  display: flex;
  justify-content: center;
`,i6=eu.default.div.withConfig({displayName:"SearchResultPage.styles__SearchPageContainerStyled",componentId:"sc-4ec22e4c-1"})`
  /* TODO: find out the width */
  width: 80%;
  padding: 40px 0 48px 0;
  display: flex;
  flex-direction: column;
  align-items: center;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding-top: 24px;
      width: 90%;
    `,"group2")}
`,i8=eu.default.div.withConfig({displayName:"SearchResultPage.styles__SearchPageContentStyled",componentId:"sc-4ec22e4c-2"})`
  padding: 24px 0;
  margin: 40px 0;
  width: 100%;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding: 0;
      margin-top: 24px;
    `,"group2")}
`,i5=eu.default.div.withConfig({displayName:"SearchResultPage.styles__NoResultsWrapperStyled",componentId:"sc-4ec22e4c-3"})`
  display: flex;
  flex-direction: column;
  align-items: center;
`,i9=eu.default.p.withConfig({displayName:"SearchResultPage.styles__NoResultsText",componentId:"sc-4ec22e4c-4"})`
  ${({theme:e})=>eu.css`
    margin-bottom: 32px;
    text-align: center;
    ${(0,nH.applyTypography)(e.bodyCopy.default.bpLarge)};

    strong {
      ${(0,nH.applyTypography)(e.bodyCopy.emphasised.bpLarge)};
    }
  `}
`,i7=eu.default.h2.withConfig({displayName:"SearchResultPage.styles__NoResultsHeaderStyled",componentId:"sc-4ec22e4c-5"})`
  ${({theme:e})=>(0,nH.applyTypography)(e.generic.headline.xSmall.bpLarge)};
  margin-bottom: 16px;
`,oe=eu.default.ul.withConfig({displayName:"SearchResultPage.styles__NoResultsSuggestionsStyled",componentId:"sc-4ec22e4c-6"})`
  ${({theme:e})=>eu.css`
    list-style-type: disc;
    ${(0,nH.applyTypography)(e.bulletList.default.bpLarge)};
    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${(0,nH.applyTypography)(e.bulletList.default.bpSmall)};
      `,"group2")}
  `}
`;eu.default.div.withConfig({displayName:"SearchResultPage.styles__ResultListContainerStyled",componentId:"sc-4ec22e4c-7"})`
  display: grid;
  gap: 24px;
`;let ot=(0,n.memo)(({searchText:e})=>(0,t.jsxs)(i5,{children:[(0,t.jsxs)(i9,{children:["Sorry there are no results for ",(0,t.jsxs)("strong",{"data-testid":"no-results-keyword",children:["'",e,"'"]})]}),(0,t.jsx)(i7,{children:"Suggestions"}),(0,t.jsxs)(oe,{children:[(0,t.jsx)("li",{children:"Make sure all words are spelled correctly"}),(0,t.jsx)("li",{children:"Try different keywords"}),(0,t.jsx)("li",{children:"Try more general keywords"})]})]})),on=({searchText:e,submittedSearchText:i,suggestions:o,onSearch:a,onSearchTextChange:r,data:l})=>{let{results:s,...d}=l,c=(0,n.useRef)(null),p=(0,n.useRef)(null);return(0,t.jsx)(i3,{children:(0,t.jsxs)(i6,{children:[(0,t.jsx)(i4.default,{searchText:e,onSearchTextChange:r,suggestions:o,onSearch:a,ref:c}),(0,t.jsxs)(i8,{children:[(0,t.jsx)(i2.default,{value:{submittedSearchText:i,inputRef:c},children:(0,t.jsx)(i1.default,{content:s,controlButtonsPortalRef:p,paginationData:d})}),p.current&&(0,i0.createPortal)((0,t.jsx)(ot,{searchText:i}),p.current)]})]})})};var oi=e.i(581620),oo=e.i(421510),oa=e.i(913122),or=e.i(699213),ol=e.i(799306),os=e.i(623886);function od(e){(0,or.default)(1,arguments);var t=(0,os.default)(e),n=t.getUTCDay();return t.setUTCDate(t.getUTCDate()-(7*(n<1)+n-1)),t.setUTCHours(0,0,0,0),t}function oc(e){(0,or.default)(1,arguments);var t=(0,os.default)(e),n=t.getUTCFullYear(),i=new Date(0);i.setUTCFullYear(n+1,0,4),i.setUTCHours(0,0,0,0);var o=od(i),a=new Date(0);a.setUTCFullYear(n,0,4),a.setUTCHours(0,0,0,0);var r=od(a);return t.getTime()>=o.getTime()?n+1:t.getTime()>=r.getTime()?n:n-1}var op=e.i(871944);function ou(e,t){(0,or.default)(1,arguments);var n,i,o,a,r,l,s,d,c=(0,op.getDefaultOptions)(),p=(0,ol.default)(null!=(n=null!=(i=null!=(o=null!=(a=null==t?void 0:t.weekStartsOn)?a:null==t||null==(r=t.locale)||null==(l=r.options)?void 0:l.weekStartsOn)?o:c.weekStartsOn)?i:null==(s=c.locale)||null==(d=s.options)?void 0:d.weekStartsOn)?n:0);if(!(p>=0&&p<=6))throw RangeError("weekStartsOn must be between 0 and 6 inclusively");var u=(0,os.default)(e),g=u.getUTCDay();return u.setUTCDate(u.getUTCDate()-(7*(g<p)+g-p)),u.setUTCHours(0,0,0,0),u}function og(e,t){(0,or.default)(1,arguments);var n,i,o,a,r,l,s,d,c=(0,os.default)(e),p=c.getUTCFullYear(),u=(0,op.getDefaultOptions)(),g=(0,ol.default)(null!=(n=null!=(i=null!=(o=null!=(a=null==t?void 0:t.firstWeekContainsDate)?a:null==t||null==(r=t.locale)||null==(l=r.options)?void 0:l.firstWeekContainsDate)?o:u.firstWeekContainsDate)?i:null==(s=u.locale)||null==(d=s.options)?void 0:d.firstWeekContainsDate)?n:1);if(!(g>=1&&g<=7))throw RangeError("firstWeekContainsDate must be between 1 and 7 inclusively");var h=new Date(0);h.setUTCFullYear(p+1,0,g),h.setUTCHours(0,0,0,0);var m=ou(h,t),f=new Date(0);f.setUTCFullYear(p,0,g),f.setUTCHours(0,0,0,0);var y=ou(f,t);return c.getTime()>=m.getTime()?p+1:c.getTime()>=y.getTime()?p:p-1}function oh(e,t){for(var n=Math.abs(e).toString();n.length<t;)n="0"+n;return(e<0?"-":"")+n}let om=function(e,t){var n=e.getUTCFullYear(),i=n>0?n:1-n;return oh("yy"===t?i%100:i,t.length)},of=function(e,t){var n=e.getUTCMonth();return"M"===t?String(n+1):oh(n+1,2)},oy=function(e,t){var n=t.length;return oh(Math.floor(e.getUTCMilliseconds()*Math.pow(10,n-3)),t.length)};function ox(e,t){var n=e>0?"-":"+",i=Math.abs(e),o=Math.floor(i/60),a=i%60;return 0===a?n+String(o):n+String(o)+(t||"")+oh(a,2)}function ob(e,t){return e%60==0?(e>0?"-":"+")+oh(Math.abs(e)/60,2):oS(e,t)}function oS(e,t){var n=Math.abs(e);return(e>0?"-":"+")+oh(Math.floor(n/60),2)+(t||"")+oh(n%60,2)}let ow={G:function(e,t,n){var i=+(e.getUTCFullYear()>0);switch(t){case"G":case"GG":case"GGG":return n.era(i,{width:"abbreviated"});case"GGGGG":return n.era(i,{width:"narrow"});default:return n.era(i,{width:"wide"})}},y:function(e,t,n){if("yo"===t){var i=e.getUTCFullYear();return n.ordinalNumber(i>0?i:1-i,{unit:"year"})}return om(e,t)},Y:function(e,t,n,i){var o=og(e,i),a=o>0?o:1-o;return"YY"===t?oh(a%100,2):"Yo"===t?n.ordinalNumber(a,{unit:"year"}):oh(a,t.length)},R:function(e,t){return oh(oc(e),t.length)},u:function(e,t){return oh(e.getUTCFullYear(),t.length)},Q:function(e,t,n){var i=Math.ceil((e.getUTCMonth()+1)/3);switch(t){case"Q":return String(i);case"QQ":return oh(i,2);case"Qo":return n.ordinalNumber(i,{unit:"quarter"});case"QQQ":return n.quarter(i,{width:"abbreviated",context:"formatting"});case"QQQQQ":return n.quarter(i,{width:"narrow",context:"formatting"});default:return n.quarter(i,{width:"wide",context:"formatting"})}},q:function(e,t,n){var i=Math.ceil((e.getUTCMonth()+1)/3);switch(t){case"q":return String(i);case"qq":return oh(i,2);case"qo":return n.ordinalNumber(i,{unit:"quarter"});case"qqq":return n.quarter(i,{width:"abbreviated",context:"standalone"});case"qqqqq":return n.quarter(i,{width:"narrow",context:"standalone"});default:return n.quarter(i,{width:"wide",context:"standalone"})}},M:function(e,t,n){var i=e.getUTCMonth();switch(t){case"M":case"MM":return of(e,t);case"Mo":return n.ordinalNumber(i+1,{unit:"month"});case"MMM":return n.month(i,{width:"abbreviated",context:"formatting"});case"MMMMM":return n.month(i,{width:"narrow",context:"formatting"});default:return n.month(i,{width:"wide",context:"formatting"})}},L:function(e,t,n){var i=e.getUTCMonth();switch(t){case"L":return String(i+1);case"LL":return oh(i+1,2);case"Lo":return n.ordinalNumber(i+1,{unit:"month"});case"LLL":return n.month(i,{width:"abbreviated",context:"standalone"});case"LLLLL":return n.month(i,{width:"narrow",context:"standalone"});default:return n.month(i,{width:"wide",context:"standalone"})}},w:function(e,t,n,i){var o=function(e,t){(0,or.default)(1,arguments);var n=(0,os.default)(e);return Math.round((ou(n,t).getTime()-(function(e,t){(0,or.default)(1,arguments);var n,i,o,a,r,l,s,d,c=(0,op.getDefaultOptions)(),p=(0,ol.default)(null!=(n=null!=(i=null!=(o=null!=(a=null==t?void 0:t.firstWeekContainsDate)?a:null==t||null==(r=t.locale)||null==(l=r.options)?void 0:l.firstWeekContainsDate)?o:c.firstWeekContainsDate)?i:null==(s=c.locale)||null==(d=s.options)?void 0:d.firstWeekContainsDate)?n:1),u=og(e,t),g=new Date(0);return g.setUTCFullYear(u,0,p),g.setUTCHours(0,0,0,0),ou(g,t)})(n,t).getTime())/6048e5)+1}(e,i);return"wo"===t?n.ordinalNumber(o,{unit:"week"}):oh(o,t.length)},I:function(e,t,n){var i=function(e){(0,or.default)(1,arguments);var t=(0,os.default)(e);return Math.round((od(t).getTime()-(function(e){(0,or.default)(1,arguments);var t=oc(e),n=new Date(0);return n.setUTCFullYear(t,0,4),n.setUTCHours(0,0,0,0),od(n)})(t).getTime())/6048e5)+1}(e);return"Io"===t?n.ordinalNumber(i,{unit:"week"}):oh(i,t.length)},d:function(e,t,n){var i,o;return"do"===t?n.ordinalNumber(e.getUTCDate(),{unit:"date"}):(i=e,o=t,oh(i.getUTCDate(),o.length))},D:function(e,t,n){var i=function(e){(0,or.default)(1,arguments);var t=(0,os.default)(e),n=t.getTime();return t.setUTCMonth(0,1),t.setUTCHours(0,0,0,0),Math.floor((n-t.getTime())/864e5)+1}(e);return"Do"===t?n.ordinalNumber(i,{unit:"dayOfYear"}):oh(i,t.length)},E:function(e,t,n){var i=e.getUTCDay();switch(t){case"E":case"EE":case"EEE":return n.day(i,{width:"abbreviated",context:"formatting"});case"EEEEE":return n.day(i,{width:"narrow",context:"formatting"});case"EEEEEE":return n.day(i,{width:"short",context:"formatting"});default:return n.day(i,{width:"wide",context:"formatting"})}},e:function(e,t,n,i){var o=e.getUTCDay(),a=(o-i.weekStartsOn+8)%7||7;switch(t){case"e":return String(a);case"ee":return oh(a,2);case"eo":return n.ordinalNumber(a,{unit:"day"});case"eee":return n.day(o,{width:"abbreviated",context:"formatting"});case"eeeee":return n.day(o,{width:"narrow",context:"formatting"});case"eeeeee":return n.day(o,{width:"short",context:"formatting"});default:return n.day(o,{width:"wide",context:"formatting"})}},c:function(e,t,n,i){var o=e.getUTCDay(),a=(o-i.weekStartsOn+8)%7||7;switch(t){case"c":return String(a);case"cc":return oh(a,t.length);case"co":return n.ordinalNumber(a,{unit:"day"});case"ccc":return n.day(o,{width:"abbreviated",context:"standalone"});case"ccccc":return n.day(o,{width:"narrow",context:"standalone"});case"cccccc":return n.day(o,{width:"short",context:"standalone"});default:return n.day(o,{width:"wide",context:"standalone"})}},i:function(e,t,n){var i=e.getUTCDay(),o=0===i?7:i;switch(t){case"i":return String(o);case"ii":return oh(o,t.length);case"io":return n.ordinalNumber(o,{unit:"day"});case"iii":return n.day(i,{width:"abbreviated",context:"formatting"});case"iiiii":return n.day(i,{width:"narrow",context:"formatting"});case"iiiiii":return n.day(i,{width:"short",context:"formatting"});default:return n.day(i,{width:"wide",context:"formatting"})}},a:function(e,t,n){var i=e.getUTCHours()/12>=1?"pm":"am";switch(t){case"a":case"aa":return n.dayPeriod(i,{width:"abbreviated",context:"formatting"});case"aaa":return n.dayPeriod(i,{width:"abbreviated",context:"formatting"}).toLowerCase();case"aaaaa":return n.dayPeriod(i,{width:"narrow",context:"formatting"});default:return n.dayPeriod(i,{width:"wide",context:"formatting"})}},b:function(e,t,n){var i,o=e.getUTCHours();switch(i=12===o?"noon":0===o?"midnight":o/12>=1?"pm":"am",t){case"b":case"bb":return n.dayPeriod(i,{width:"abbreviated",context:"formatting"});case"bbb":return n.dayPeriod(i,{width:"abbreviated",context:"formatting"}).toLowerCase();case"bbbbb":return n.dayPeriod(i,{width:"narrow",context:"formatting"});default:return n.dayPeriod(i,{width:"wide",context:"formatting"})}},B:function(e,t,n){var i,o=e.getUTCHours();switch(i=o>=17?"evening":o>=12?"afternoon":o>=4?"morning":"night",t){case"B":case"BB":case"BBB":return n.dayPeriod(i,{width:"abbreviated",context:"formatting"});case"BBBBB":return n.dayPeriod(i,{width:"narrow",context:"formatting"});default:return n.dayPeriod(i,{width:"wide",context:"formatting"})}},h:function(e,t,n){if("ho"===t){var i,o,a=e.getUTCHours()%12;return 0===a&&(a=12),n.ordinalNumber(a,{unit:"hour"})}return i=e,o=t,oh(i.getUTCHours()%12||12,o.length)},H:function(e,t,n){var i,o;return"Ho"===t?n.ordinalNumber(e.getUTCHours(),{unit:"hour"}):(i=e,o=t,oh(i.getUTCHours(),o.length))},K:function(e,t,n){var i=e.getUTCHours()%12;return"Ko"===t?n.ordinalNumber(i,{unit:"hour"}):oh(i,t.length)},k:function(e,t,n){var i=e.getUTCHours();return(0===i&&(i=24),"ko"===t)?n.ordinalNumber(i,{unit:"hour"}):oh(i,t.length)},m:function(e,t,n){var i,o;return"mo"===t?n.ordinalNumber(e.getUTCMinutes(),{unit:"minute"}):(i=e,o=t,oh(i.getUTCMinutes(),o.length))},s:function(e,t,n){var i,o;return"so"===t?n.ordinalNumber(e.getUTCSeconds(),{unit:"second"}):(i=e,o=t,oh(i.getUTCSeconds(),o.length))},S:function(e,t){return oy(e,t)},X:function(e,t,n,i){var o=(i._originalDate||e).getTimezoneOffset();if(0===o)return"Z";switch(t){case"X":return ob(o);case"XXXX":case"XX":return oS(o);default:return oS(o,":")}},x:function(e,t,n,i){var o=(i._originalDate||e).getTimezoneOffset();switch(t){case"x":return ob(o);case"xxxx":case"xx":return oS(o);default:return oS(o,":")}},O:function(e,t,n,i){var o=(i._originalDate||e).getTimezoneOffset();switch(t){case"O":case"OO":case"OOO":return"GMT"+ox(o,":");default:return"GMT"+oS(o,":")}},z:function(e,t,n,i){var o=(i._originalDate||e).getTimezoneOffset();switch(t){case"z":case"zz":case"zzz":return"GMT"+ox(o,":");default:return"GMT"+oS(o,":")}},t:function(e,t,n,i){return oh(Math.floor((i._originalDate||e).getTime()/1e3),t.length)},T:function(e,t,n,i){return oh((i._originalDate||e).getTime(),t.length)}};var ov=function(e,t){switch(e){case"P":return t.date({width:"short"});case"PP":return t.date({width:"medium"});case"PPP":return t.date({width:"long"});default:return t.date({width:"full"})}},o$=function(e,t){switch(e){case"p":return t.time({width:"short"});case"pp":return t.time({width:"medium"});case"ppp":return t.time({width:"long"});default:return t.time({width:"full"})}};let oC={p:o$,P:function(e,t){var n,i=e.match(/(P+)(p+)?/)||[],o=i[1],a=i[2];if(!a)return ov(e,t);switch(o){case"P":n=t.dateTime({width:"short"});break;case"PP":n=t.dateTime({width:"medium"});break;case"PPP":n=t.dateTime({width:"long"});break;default:n=t.dateTime({width:"full"})}return n.replace("{{date}}",ov(o,t)).replace("{{time}}",o$(a,t))}};var ok=e.i(736641),oj=["D","DD"],o_=["YY","YYYY"];function oT(e,t,n){if("YYYY"===e)throw RangeError("Use `yyyy` instead of `YYYY` (in `".concat(t,"`) for formatting years to the input `").concat(n,"`; see: https://github.com/date-fns/date-fns/blob/master/docs/unicodeTokens.md"));if("YY"===e)throw RangeError("Use `yy` instead of `YY` (in `".concat(t,"`) for formatting years to the input `").concat(n,"`; see: https://github.com/date-fns/date-fns/blob/master/docs/unicodeTokens.md"));if("D"===e)throw RangeError("Use `d` instead of `D` (in `".concat(t,"`) for formatting days of the month to the input `").concat(n,"`; see: https://github.com/date-fns/date-fns/blob/master/docs/unicodeTokens.md"));if("DD"===e)throw RangeError("Use `dd` instead of `DD` (in `".concat(t,"`) for formatting days of the month to the input `").concat(n,"`; see: https://github.com/date-fns/date-fns/blob/master/docs/unicodeTokens.md"))}var oI=e.i(67708),oN=/[yYQqMLwIdDecihHKkms]o|(\w)\1*|''|'(''|[^'])+('|$)|./g,oB=/P+p+|P+|p+|''|'(''|[^'])+('|$)|./g,oL=/^'([^]*?)'?$/,oM=/''/g,oP=/[a-zA-Z]/;function oD(e,t,n){(0,or.default)(2,arguments);var i,o,a,r,l,s,d,c,p,u,g,h,m,f,y,x,b,S,w=String(t),v=(0,op.getDefaultOptions)(),$=null!=(i=null!=(o=null==n?void 0:n.locale)?o:v.locale)?i:oI.default,C=(0,ol.default)(null!=(a=null!=(r=null!=(l=null!=(s=null==n?void 0:n.firstWeekContainsDate)?s:null==n||null==(d=n.locale)||null==(c=d.options)?void 0:c.firstWeekContainsDate)?l:v.firstWeekContainsDate)?r:null==(p=v.locale)||null==(u=p.options)?void 0:u.firstWeekContainsDate)?a:1);if(!(C>=1&&C<=7))throw RangeError("firstWeekContainsDate must be between 1 and 7 inclusively");var k=(0,ol.default)(null!=(g=null!=(h=null!=(m=null!=(f=null==n?void 0:n.weekStartsOn)?f:null==n||null==(y=n.locale)||null==(x=y.options)?void 0:x.weekStartsOn)?m:v.weekStartsOn)?h:null==(b=v.locale)||null==(S=b.options)?void 0:S.weekStartsOn)?g:0);if(!(k>=0&&k<=6))throw RangeError("weekStartsOn must be between 0 and 6 inclusively");if(!$.localize)throw RangeError("locale must contain localize property");if(!$.formatLong)throw RangeError("locale must contain formatLong property");var j=(0,os.default)(e);if(!(0,oo.default)(j))throw RangeError("Invalid time value");var _=(0,ok.default)(j),T=function(e,t){(0,or.default)(2,arguments);var n=(0,ol.default)(t);return(0,oa.default)(e,-n)}(j,_),I={firstWeekContainsDate:C,weekStartsOn:k,locale:$,_originalDate:j};return w.match(oB).map(function(e){var t=e[0];return"p"===t||"P"===t?(0,oC[t])(e,$.formatLong):e}).join("").match(oN).map(function(i){if("''"===i)return"'";var o,a,r=i[0];if("'"===r){return(a=(o=i).match(oL))?a[1].replace(oM,"'"):o}var l=ow[r];if(l)return null!=n&&n.useAdditionalWeekYearTokens||-1===o_.indexOf(i)||oT(i,t,String(e)),null!=n&&n.useAdditionalDayOfYearTokens||-1===oj.indexOf(i)||oT(i,t,String(e)),l(T,i,$.localize,I);if(r.match(oP))throw RangeError("Format string contains an unescaped latin alphabet character `"+r+"`");return i}).join("")}let oE=eu.default.nav.withConfig({displayName:"Breadcrumbs.styles__BreadcrumbsContainerStyled",componentId:"sc-7239d51e-0"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
    padding: 0;

    & a:hover {
      text-decoration: underline;
    }
    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        margin-left: 0;
      `,"group2")};
  `}
`,oR=eu.default.ul.withConfig({displayName:"Breadcrumbs.styles__BreadcrumbsListStyled",componentId:"sc-7239d51e-1"})`
  display: inline-flex;
  gap: 8px;
  flex-wrap: wrap;

  svg {
    display: inline-block;
    vertical-align: text-top;
    width: 24px;
  }
`,oF=eu.default.li.withConfig({displayName:"Breadcrumbs.styles__BreadcrumbsListItemStyled",componentId:"sc-7239d51e-2"})`
  display: flex;
  gap: 8px;
  padding: 6px 0;
`,oO=({items:e})=>(0,t.jsx)(oE,{children:(0,t.jsx)(oR,{children:e.map(({title:n,slug:i},o)=>(0,t.jsxs)(oF,{children:[(0,t.jsx)(nA.default,{condition:!!i,wrapper:e=>(0,t.jsx)(nO.default,{href:i,analyticsProps:{item_name:n,item_type:"breadcrumbs"},children:e}),children:(0,t.jsx)("span",{children:n})}),o+1<e.length&&(0,t.jsx)(e4.default,{testId:"section-title-chevron",name:"arrows:chevron-right"})]},`breadcrumb-${o}`))})}),oA=eu.default.div.withConfig({displayName:"DaySelector.styles__SelectorGridStyled",componentId:"sc-c70333cb-0"})`
  display: grid;
  grid-template-rows: repeat(8, 1fr);
  grid-template-columns: repeat(4, 248px);
  grid-auto-flow: column;
  width: fit-content;
  row-gap: 8px;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-template-columns: repeat(4, 232px);
    `,"group5")}

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-template-rows: repeat(8, 1fr);
      grid-template-columns: repeat(4, 172px);
    `,"group4")}

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-template-rows: repeat(11, 1fr);
      grid-template-columns: repeat(3, 178px);
    `,"group3")}

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      grid-template-rows: repeat(16, 1fr);
      grid-template-columns: repeat(2, 156px);
      row-gap: 16px;
    `,"group2")};
`,oH=eu.default.a.withConfig({displayName:"DaySelector.styles__SelectorDayStyled",componentId:"sc-c70333cb-1"})`
  ${({theme:e})=>eu.css`
    display: block;
    ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
    color: ${e.interactive1.onDefaultBG.default.value};
    padding: 6px 0;

    &:hover {
      text-decoration: underline;
    }
  `}
`,oU=({year:e,month:n,day:i,basePath:o,onSelect:a})=>{let r=e=>String(e).padStart(2,"0"),l=`${i} ${oD(new Date(e,n-1),"MMMM")}`,s=`${o}/${r(n)}/${r(i)}`;return(0,t.jsx)(nO.default,{styledAnchor:oH,onClick:e=>{a&&(e.preventDefault(),a({month:n,day:i}))},href:s,analyticsProps:{item_name:`${l} ${e}`},children:l},`${n}-${i}`)},oz=({startDate:e,endDate:i=new Date,onSelect:o,basePath:a="/content-index"})=>{let r=(0,n.useMemo)(()=>(function(e,t=new Date){if(e>t)return[];let n=[];for(;e<=t;)n.push({month:e.getMonth()+1,day:e.getDate()}),e.setDate(e.getDate()+1);return n})(e,i),[e,i]),l=e.getFullYear();return(0,t.jsx)(oA,{children:r.map(({month:e,day:n})=>(0,t.jsx)(oU,{year:l,month:e,day:n,basePath:a,onSelect:o},`${e}-${n}`))})};var oY=e.i(848e3);let oG=(0,eu.default)(M.ContainerStyled).withConfig({displayName:"SeoArchiveMonthPage.styles__SeoArchiveMonthPageContainerStyled",componentId:"sc-dae2be30-0"})`
  gap: 0;
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding: 0 16px;
    `,"group2")}
`,oV=eu.default.h1.withConfig({displayName:"SeoArchiveMonthPage.styles__SeoArchiveMonthPageTitleStyled",componentId:"sc-dae2be30-1"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.nav.title.level3.default)};
    text-align: center;
    padding: 25px 0;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${(0,nH.applyTypography)(e.nav.title.level3.defaultMobile)};
        padding: 12px 0;
      `,"group2")}
  `}
`,oW=({startDate:e,endDate:n})=>{let i=oD(e,"MMMM"),o=oD(e,"yyyy"),a=[{title:o,slug:`/${oY.SEO_ARCHIVE_INDEX_SLUG}/${o}`},{title:i}];return(0,t.jsxs)(oG,{$type:"wide",children:[(0,t.jsx)(oV,{children:`${oD(e,"MMMM yyyy")}`}),(0,t.jsxs)(eN.default,{columns:24,rowGap:16,group2:{columns:12},children:[(0,t.jsx)(eB.default,{colStart:3,colSpan:20,group5:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(oO,{items:a})}),(0,t.jsx)(eB.default,{colStart:3,colSpan:20,group5:{colStart:1,colSpan:24},group2:{colStart:1,colSpan:12},children:(0,t.jsx)(oz,{startDate:e,endDate:n,basePath:`/${oY.SEO_ARCHIVE_INDEX_SLUG}/${o}`})})]})]})},oq=function(...e){let[,,t]=e,{query:n}=(0,nw.useAppRouter)(),{data:i=[],isLoading:a}=(0,o.default)(t),{page:r="1"}=n,l=Number(r);return{results:i.slice((l-1)*9,9*l),pageSize:9,total:i.length,isLoading:a,page:l}},oX=function(...e){let{type:t}=(0,c.usePageData)();return(i.ContentType.SeoArchiveResultPage,oq)(...e)};var oQ=e.i(452537),oQ=oQ,oK=e.i(554692);let oJ=(0,eu.default)(M.ContainerStyled).withConfig({displayName:"SeoArchiveResultPage.styles__SeoArchiveResultPageContainerStyled",componentId:"sc-ad8eb281-0"})`
  gap: 0;
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding: 0 16px;
    `,"group2")};
`,oZ=eu.default.div.withConfig({displayName:"SeoArchiveResultPage.styles__SeoArchiveResultsWrapperStyled",componentId:"sc-ad8eb281-1"})`
  margin-bottom: 48px;
  display: flex;
  flex-direction: column;
  gap: 24px;
`,o0=eu.default.div.withConfig({displayName:"SeoArchiveResultPage.styles__SeoArchivePaginationWrapperStyled",componentId:"sc-ad8eb281-2"})`
  display: flex;
  justify-content: center;
`,o1=eu.default.div.withConfig({displayName:"SeoArchiveResultPage.styles__SeoArchiveNoResultStyled",componentId:"sc-ad8eb281-3"})`
  ${({theme:e})=>eu.css`
    display: flex;
    justify-content: center;
    ${(0,nH.applyTypography)(e.headline.small.bpLarge)};

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${(0,nH.applyTypography)(e.headline.small.bpSmall)};
      `,"group2")};
  `}
`,o2=eu.default.h1.withConfig({displayName:"SeoArchiveResultPage.styles__SeoArchiveResultPageTitleStyled",componentId:"sc-ad8eb281-4"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.nav.title.level3.default)};
    text-align: center;
    padding: 25px 0;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${(0,nH.applyTypography)(e.nav.title.level3.defaultMobile)};
        padding: 12px 0;
      `,"group2")}
  `}
`,o4=({date:e,results:n,currentPage:i,pageSize:o,total:r,onPageChange:l})=>{let s=e.getMonth(),d=oD(e,"MMMM"),c=oD(e,"yyyy"),p=r>0,u=[{title:c,slug:`/${oY.SEO_ARCHIVE_INDEX_SLUG}/${c}`},{title:d,slug:`/${oY.SEO_ARCHIVE_INDEX_SLUG}/${c}/${s+1}`},{title:`${oD(e,"d")} ${d}`}];return(0,t.jsxs)(oJ,{$type:"wide",children:[(0,t.jsx)(o2,{children:`${oD(e,"d MMMM yyyy")}`}),(0,t.jsx)(oO,{items:u}),(0,t.jsxs)(oZ,{children:[!p&&(0,t.jsx)(o1,{children:"No results available for this date"}),n.map((e,i)=>(0,t.jsx)(oK.default,{...e,title:e.title,type:"liverpool",hideBottomBorder:i===n.length-1,formatType:"seo-archive"},`seo-archive-result-${i}`))]}),(0,t.jsx)(o0,{children:(0,t.jsx)(a.Pagination,{currentPage:i,itemsTotalCount:r,itemsPerPage:o,onPageChange:l,pageRangeDisplayed:oY.SEO_ARCHIVE_ITEMS_PER_RESULTS_PAGE})})]})},o3=eu.default.div.withConfig({displayName:"YearMonthSelector.styles__SelectorWrapperStyled",componentId:"sc-65239e8c-0"})``,o6=eu.default.div.withConfig({displayName:"YearMonthSelector.styles__SelectorYearContainerStyled",componentId:"sc-65239e8c-1"})``,o8=eu.default.div.withConfig({displayName:"YearMonthSelector.styles__SelectorYearStyled",componentId:"sc-65239e8c-2"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.generic.headline.small.bpLarge)};
    margin-bottom: 16px;
  `}
`,o5=eu.default.div.withConfig({displayName:"YearMonthSelector.styles__SelectorMonthsContainerStyled",componentId:"sc-65239e8c-3"})`
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;

  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      display: inline-flex;
      column-gap: 16px;
      row-gap: 12px;
      flex-direction: row;
      flex-wrap: wrap;
    `,"group2")}
`,o9=eu.default.a.withConfig({displayName:"YearMonthSelector.styles__SelectorMonthStyled",componentId:"sc-65239e8c-4"})`
  ${({theme:e})=>eu.css`
    display: inline-flex;
    ${(0,nH.applyTypography)(e.textLink.large.regular.bpLarge)};
    color: ${e.interactive1.onDefaultBG.default.value};
    padding: 6px 0;

    &:hover {
      text-decoration: underline;
    }
  `}
`,o7=({startDate:e,endDate:i=new Date,onSelect:o,basePath:a="/content-index"})=>{let r=(0,n.useMemo)(()=>(function(e,t=new Date){if(e>t)throw Error("startDate must be before endDate");let n={},i=new Date(e.getFullYear(),e.getMonth(),1),o=new Date(t.getFullYear(),t.getMonth(),t.getDate());for(;i<o;){let e=i.getFullYear();n[e]||(n[e]=[]),n[e].push(i.getMonth()+1),i.setMonth(i.getMonth()+1)}return n})(e,i),[e,i]);return(0,t.jsx)(o3,{"data-testid":"year-month-selector",children:(0,t.jsx)(nh.GridStyled,{$columns:[1,1,3,4,4,4],$gridGap:["16px","16px","40px","40px","40px","40px"],children:Object.keys(r).reverse().map(e=>(0,t.jsxs)(o6,{children:[(0,t.jsx)(o8,{children:e}),(0,t.jsx)(o5,{children:r[e].map(n=>(0,t.jsx)(nO.default,{styledAnchor:o9,onClick:t=>{var i;return i=Number(e),void(o&&(t.preventDefault(),o?.({year:i,month:n})))},href:`${a}/${e}/${String(n).padStart(2,"0")}`,disableAnalytics:!0,children:oD(new Date(Number(e),n-1),"MMMM")},`month-${n}`))})]},`year-${e}`))})})},ae=(0,eu.default)(M.ContainerStyled).withConfig({displayName:"SeoArchiveIndexPage.styles__SeoArchiveIndexPageContainerStyled",componentId:"sc-de5d92ff-0"})`
  gap: 0;
  ${(0,eg.applyStylesForBreakpoints)(eu.css`
      padding: 0 16px;
    `,"group2")}
`,at=eu.default.h1.withConfig({displayName:"SeoArchiveIndexPage.styles__SeoArchiveIndexPageTitleStyled",componentId:"sc-de5d92ff-1"})`
  ${({theme:e})=>eu.css`
    ${(0,nH.applyTypography)(e.nav.title.level3.default)};
    text-align: center;
    padding: 25px 0;

    ${(0,eg.applyStylesForBreakpoints)(eu.css`
        ${(0,nH.applyTypography)(e.nav.title.level3.defaultMobile)};
        padding: 12px 0;
      `,"group2")}
  `}
`,an={[i.ContentType.Article]:nM,[i.ContentType.BookmarksPage]:()=>{let e=(0,l.useFeatureFlag)("bookmarking"),n=(0,l.useFeatureFlag)("follow-brand-function");return e||n?(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(s.default,{isPreCurated:!1,isBookmarksPage:!0,title:"Saved",mainNavigation:[]}),(0,t.jsx)(a.SavedItemsPage,{})]}):(0,t.jsx)(r.default,{})},[i.ContentType.FiveHundredPage]:nP.default,[i.ContentType.IndexPage]:nD.default,[i.ContentType.ListingPage]:nD.default,[i.ContentType.LongFormVideo]:()=>{let e=(0,nR.useSubscriptionContext)(),a=(0,n.useMemo)(()=>e.isSubscriptionAllowed,[e.isSubscriptionAllowed]),{subtype:r}=(0,c.usePageData)(),l=(0,d.useCurrentSlug)(),{data:s}=(0,o.default)(l),p=(0,n.useMemo)(()=>{switch(r){case i.ContentSubtype.Episode:return it;case i.ContentSubtype.Series:return iq}},[r]);return(0,iX.useIsMobileWebview)()?(0,t.jsx)(iQ.NotFoundPage,{}):(0,t.jsxs)(t.Fragment,{children:[(0,t.jsx)(nE.default,{isSubscriptionAllowed:a}),(0,t.jsx)(p,{...s})]})},[i.ContentType.NotFoundPage]:iQ.NotFoundPage,[i.ContentType.SearchPage]:()=>{let[e,i]=(0,n.useState)(""),[o,a]=(0,n.useState)(""),{query:r,push:l}=(0,nw.useAppRouter)(),{page:s="1",q:d}=r,c=Math.min(parseInt(s,10),oi.SEARCH_RESULTS_MAX_PAGES).toString(),p=(0,iZ.getSearchUrl)({terms:(o||d)?.toString(),page:c}),{data:u}=(0,iJ.default)(p),g=(0,iK.default)(async e=>await l((0,iZ.getSearchUrl)({q:e})),500);return(0,n.useEffect)(()=>{i(d),a(d)},[d]),(0,t.jsx)(on,{searchText:e||"",data:u,submittedSearchText:o,onSearch:g,onSearchTextChange:i})},[i.ContentType.SeoArchiveIndexPage]:()=>{let e=new Date(oY.SEO_ARCHIVE_START_DATE);return(0,t.jsxs)(ae,{$type:"wide",children:[(0,t.jsx)(at,{children:"BBC.com Content Index"}),(0,t.jsx)(o7,{startDate:e,basePath:`/${oY.SEO_ARCHIVE_INDEX_SLUG}`})]})},[i.ContentType.SeoArchiveMonthPage]:()=>{let[e,n]=(0,d.useCurrentSlug)().slice(-2),i=new Date(Number(e),Number(n)-1,1),o=new Date(Number(e),Number(n),0),a=new Date,r=new Date(a);r.setDate(a.getDate()-1);let l=r<o?r:o;return(0,t.jsx)(oW,{startDate:i,endDate:l})},[i.ContentType.SeoArchiveResultPage]:()=>{let e=(0,d.useCurrentSlug)(),[n,i,o]=e.slice(-3),a=new Date(Number(n),Number(i)-1,Number(o)),r=oD(a,"d MMMM yyyy"),{total:l,pageSize:s,page:c,results:p}=oX({},void 0,e);return(0,t.jsx)(oQ.default,{value:{page:c,keyword:r},children:(0,t.jsx)(o4,{results:p,pageSize:s,currentPage:c,date:a,total:l})})},[i.ContentType.TopicPage]:nD.default,[i.ContentType.Video]:nM},ai=(0,n.createContext)(an),{Provider:ao}=ai;var aa=e.i(500131);let ar=(0,n.memo)(e=>{let{type:a,subtype:r,page:l,analytics:s,metadata:d,userAgent:c,statusCode:p}=e,{os:u,browser:g}=c,h=(0,n.useContext)(ai)[a],[m]=Object.values(l),{isSponsored:f,id:y}=m,{contentId:x}=s??{},b=d?.promoHeadline||"",S={type:a||i.ContentType.Article,subtype:r,pageTitle:b,isSponsored:!!f,os:u,browser:g,urn:x||y||null,id:y,statusCode:p};return h?(0,t.jsx)(o.SWRConfig,{value:{fallback:l},children:(0,t.jsx)(aa.PageDataProvider,{value:S,children:(0,t.jsx)(h,{})})}):null});e.s(["__N_SSP",0,!0,"default",0,ar],146904)},929959,(e,t,n)=>{let i="/[[...slug]]";(window.__NEXT_P=window.__NEXT_P||[]).push([i,()=>e.r(146904)]),t.hot&&t.hot.dispose(function(){window.__NEXT_P.push([i])})}]);