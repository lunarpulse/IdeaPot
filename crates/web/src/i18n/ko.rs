//! Korean catalog. Same keys as English; a missing key does not compile.

use std::borrow::Cow;

use super::Msg;

pub(super) fn text(msg: Msg) -> Cow<'static, str> {
    match msg {
        Msg::ProductName => "IdeaPot".into(),
        Msg::PageTitleSignIn => "로그인 · IdeaPot".into(),
        Msg::PageTitleTopics => "사안 · IdeaPot".into(),
        Msg::SignInHeading => "IdeaPot에 로그인".into(),
        Msg::SignInInvalid => "계정 핸들 또는 비밀번호가 올바르지 않습니다. 다시 시도하세요.".into(),
        Msg::AccountHandleLabel => "계정 핸들".into(),
        Msg::PasswordLabel => "비밀번호".into(),
        Msg::SignInAction => "로그인".into(),
        Msg::HomeHeading => "사안".into(),
        Msg::SkipToContent => "본문으로 건너뛰기".into(),
        Msg::OpenTopicAction => "새 사안 열기".into(),
        Msg::OpenTopicDescription => "이 작업 공간에 새 사안을 엽니다. 양식은 아래에 열립니다.".into(),
        Msg::TopicTitleLabel => "제목".into(),
        Msg::TopicPurposeLabel => "목적".into(),
        Msg::OpenTopicSubmit => "사안 열기".into(),
        Msg::OpenTopicClose => "양식 닫기".into(),
        Msg::OpenTopicWorking => "사안을 여는 중…".into(),
        Msg::OpenTopicUnknown => "사안이 열렸는지 확인하지 못했습니다. 다시 사안 열기를 누르면 같은 요청을 보내므로 두 번 열리지 않습니다.".into(),
        Msg::OpenTopicRejected(reason) => format!("사안을 열지 못했습니다: {reason}").into(),
        Msg::YourTopicsHeading => "내 사안".into(),
        Msg::TopicsEmpty => "아직 사안이 없습니다. 사안을 열어 시작하세요.".into(),
        Msg::TopicsLoadFailed => "사안 목록을 불러오지 못했습니다.".into(),
        Msg::TopicsLoading => "사안 목록을 불러오는 중…".into(),
        Msg::TopicVersion(version) => format!("버전 {version}").into(),
        Msg::TopicUnavailableHeading => "사안을 열 수 없음".into(),
        Msg::TopicUnavailableBody => "이 사안을 불러올 수 없습니다.".into(),
        Msg::TopicAccessHint => "접근할 수 있어야 한다고 생각하면 작업 공간 관리자에게 문의하세요.".into(),
        Msg::TopicRefreshRetry => "사안 다시 불러오기".into(),
        Msg::RefusalGeneric => "요청이 거절되었습니다.".into(),
        Msg::LocaleCurrent => "화면 언어: 한국어".into(),
        Msg::LocaleSwitchAction => "View in English".into(),
        Msg::AttentionCategoryExpertRequests => "전문가 요청".into(),
        Msg::AttentionCategoryChanges => "나에게 영향을 주는 변경".into(),
        Msg::AttentionCategoryDissent => "반대 의견과 조건부 전제".into(),
        Msg::AttentionImportanceHigh => "중요".into(),
        Msg::AttentionImportanceNormal => "보통".into(),
        Msg::AttentionDeliveryImmediate => "즉시".into(),
        Msg::AttentionDeliveryDaily => "하루에 한 번".into(),
        Msg::AttentionSettings {
            expert_requests,
            changes,
        } => format!(
            "알림: 전문가 요청 — {expert_requests} · 나에게 영향을 주는 변경 — {changes} · 반대 의견과 조건부 전제 — 항상 즉시"
        )
        .into(),
        Msg::AttentionSummary {
            day,
            category,
            count,
        } => format!(
            "{day} UTC 일일 요약 — {category}: 그날의 항목 {count}개가 아직 내 행동을 기다립니다."
        )
        .into(),
        Msg::AttentionPremise {
            state,
            previous,
            condition,
        } => {
            let was = match previous {
                Some(previous) => format!(" (이전: {previous})"),
                None => String::new(),
            };
            let condition = condition.unwrap_or_else(|| "알 수 없음".to_owned());
            format!("전제: {state}{was} · 조건: {condition}").into()
        }
        Msg::AttentionConditions(conditions) => {
            let conditions = if conditions.is_empty() {
                "없음".to_owned()
            } else {
                conditions
            };
            format!("조건: {conditions}").into()
        }
        Msg::AttentionNewForYou { category, reason } => {
            format!("새 항목: {category} — {reason}").into()
        }
        Msg::AttentionHeading => "내게 필요한 행동".into(),
        Msg::AttentionIntro => "이 목록은 나만 볼 수 있습니다. 지금 내가 행동할 수 있는 항목을 보여 줍니다. 읽음으로 표시해도 항목은 사라지지 않으며, 여기서는 이해, 입장, 합의를 기록하지 않습니다.".into(),
        Msg::AttentionLoadFailed => "행동 항목을 불러오지 못했습니다.".into(),
        Msg::AttentionRetry => "행동 항목 다시 불러오기".into(),
        Msg::AttentionChangeHint => "내 사안 어디에서든 공유 설정에서 바꿀 수 있습니다.".into(),
        Msg::AttentionNotificationSettingsLink => "알림 설정".into(),
        Msg::AttentionDailySummariesLabel => "일일 요약".into(),
        Msg::AttentionNothing => "지금 내게 필요한 행동이 없습니다.".into(),
        Msg::AttentionItemsLabel => "행동 항목".into(),
        Msg::AttentionMarkAll => "모두 읽음으로 표시".into(),
        Msg::AttentionLoading => "행동 항목을 불러오는 중…".into(),
        Msg::AttentionMarked => "읽음으로 표시했습니다.".into(),
        Msg::AttentionMarkFailed => "읽음으로 표시하지 못했습니다. 다시 시도하세요.".into(),
        Msg::AttentionTopic(title) => format!("사안: {title}").into(),
        Msg::AttentionReason(reason) => format!("이유: {reason}").into(),
        Msg::AttentionImpact(impact) => format!("영향: {impact}").into(),
        Msg::AttentionAction(action) => format!("필요한 행동: {action}").into(),
        Msg::AttentionSince(since) => format!("시작 {since}").into(),
        Msg::AttentionRead => "읽음".into(),
        Msg::AttentionUnread => "읽지 않음".into(),
        Msg::AttentionMarkRead => "읽음으로 표시".into(),
        Msg::NavLabel => "공간과 사안".into(),
        Msg::NavWorkspaceGroup => "공간".into(),
        Msg::NavHome => "공간 홈".into(),
        Msg::NavCurrentLocation => "현재 위치".into(),
        Msg::NavCurrentTopicGroup => "현재 사안".into(),
        Msg::NavMainFlow => "주 흐름".into(),
        Msg::NavOtherAreas => "그 밖".into(),
        Msg::AreaOverview => "개요".into(),
        Msg::AreaEvidence => "근거와 주장".into(),
        Msg::AreaUnderstanding => "이해와 입장".into(),
        Msg::AreaDecision => "결정".into(),
        Msg::AreaImpact => "영향".into(),
        Msg::AreaArtifacts => "산출물".into(),
        Msg::AreaConcepts => "개념".into(),
        Msg::AreaClientRelay => "고객 중계".into(),
        Msg::AreaSharingSettings => "공유 설정".into(),
        Msg::IdentitySignedInAs(handle) => format!("로그인: {handle}").into(),
        Msg::IdentitySignedIn => "로그인됨".into(),
        Msg::SignOutAction => "로그아웃".into(),
        Msg::NavOpen => "탐색 열기".into(),
        Msg::PageTitleArea { area, topic } => format!("{area} · {topic} · IdeaPot").into(),
        Msg::PageTitleNotFound => "페이지를 찾을 수 없음 · IdeaPot".into(),
        Msg::NotFoundHeading => "페이지를 찾을 수 없음".into(),
        Msg::NotFoundBody => "이 주소에는 IdeaPot 화면이 없습니다.".into(),
        Msg::GoHome => "공간 홈으로 가기".into(),
        Msg::ShellErrorHeading => "이 화면을 보여 줄 수 없습니다".into(),
        Msg::ShellErrorBody => {
            "예기치 않은 문제로 이 화면이 멈췄습니다. 다시 시도하거나 공간 홈으로 가세요.".into()
        }
        Msg::ShellErrorRetry => "다시 시도".into(),
        Msg::ViewRefreshed => "화면을 새로 고쳤습니다.".into(),
        Msg::NextStepHeading => "다음 한 걸음".into(),
        Msg::NextStepNone => "지금 내게 필요한 행동이 없습니다.".into(),
        Msg::OverviewGuidance => "순서가 아니라 안내입니다. 따르지 않아도 모든 영역과 허용된 행동을 그대로 쓸 수 있습니다.".into(),
        Msg::AttentionNoOther => "다른 행동 없음".into(),
        Msg::ContextSummaryHeading => "현재 맥락".into(),
        Msg::ContextSummaryNote => {
            "볼 수 있는 내용으로 만든 정해진 요약입니다. AI가 만들지 않았습니다.".into()
        }
        Msg::ViewClaim(title) => format!("주장 보기: {title}").into(),
        Msg::InaccessibleEvidence(count) => format!(
            "인용 근거 {count}개에 접근할 수 없습니다. 독립 검토의 한계이며 반박이 아닙니다."
        )
        .into(),
        Msg::RelatedMembersHeading => "관련 구성원".into(),
        Msg::RelatedMember { handle, reason } => format!("{handle}: {reason}").into(),
        Msg::ScopeObjectionLink => "참여 범위와 이의".into(),
        Msg::AreaStatusHeading => "영역별 상태".into(),
        Msg::AreaStatusEvidence {
            materials,
            claims,
            inaccessible,
        } => {
            if inaccessible == 0 {
                format!("자료 {materials}개 · 주장 {claims}개").into()
            } else {
                format!(
                    "자료 {materials}개 · 주장 {claims}개 · 접근할 수 없는 근거 {inaccessible}개"
                )
                .into()
            }
        }
        Msg::AreaOpen(area) => format!("{area} 열기").into(),
        Msg::HeaderPurpose(purpose) => format!("목적: {purpose}").into(),
        Msg::HeaderVersions { purpose, topic } => {
            format!("목적 v{purpose} · 사안 v{topic}").into()
        }
        Msg::PurposeChanged { by, at, reason } => {
            format!("{by}님이 {at}에 바꿈: {reason}").into()
        }
        Msg::FreshnessCurrent => "최신 상태입니다".into(),
        Msg::FreshnessUpdating => "새로 읽는 중…".into(),
        Msg::FreshnessNotCurrent => {
            "최신 아님: 새 내용을 불러오지 못했습니다. 지금 보이는 내용은 그대로 두었습니다.".into()
        }
        Msg::ReadAgain => "다시 읽기".into(),
        Msg::ContentViewsLabel => "콘텐츠 뷰".into(),
        Msg::ContentViewExploration => "탐색 보기".into(),
        Msg::ContentViewOfficial => "공식 보기".into(),
        Msg::ViewSelected => "선택됨".into(),
        Msg::TopicLoading => "사안을 불러오는 중…".into(),
        Msg::TopicContentFailed => "이 사안의 내용을 불러오지 못했습니다.".into(),
        Msg::ClaimsHeading => "주장".into(),
        Msg::RecordClaimOpen => "주장 기록".into(),
        Msg::FormClose => "닫기".into(),
        Msg::ClaimMeta {
            state,
            form,
            contributor,
        } => format!("{state} · {form} · 기여자: {contributor}").into(),
        Msg::ClaimNotAdopted => "참으로 채택하지 않음".into(),
        Msg::ClaimCondition(condition) => format!("조건: {condition}").into(),
        Msg::ClaimScope(scope) => format!("유효 범위: {scope}").into(),
        Msg::ValueUnknown => "알 수 없음".into(),
        Msg::ClaimUntitled => "주장".into(),
        Msg::CitationVersion { title, version } => format!("{title} v{version}").into(),
        Msg::CitationNow(version) => format!(" (현재 v{version})").into(),
        Msg::ClaimEvidenceChanged => {
            "최신 아님: 이 주장을 기록한 뒤 인용 근거가 바뀌었습니다. 재검토가 필요합니다.".into()
        }
        Msg::ReviewImpact => "영향 검토".into(),
        Msg::ClaimEvidenceUnavailable(count) => format!(
            "근거가 철회되었거나 쓸 수 없습니다 — 인용 근거 {count}개. 재검토가 필요합니다."
        )
        .into(),
        Msg::PrivateRevision { previous, current } => format!(
            "인용 자료가 바뀌었습니다: v{previous} → v{current}(나만 보는 내 자료) — 재검토 필요"
        )
        .into(),
        Msg::ClientStatementChanged => "최신 아님: 이 주장이 해석한 고객 진술이 정정되었거나 고객이 나중에 대체했습니다. 재검토가 필요합니다.".into(),
        Msg::MeaningCorrected => "이 주장과 연결된 개념 의미가 정정되었습니다.".into(),
        Msg::TeamInterpretationOf => "팀 해석(고객 진술이 아니라 팀이 쓴 것)의 대상:".into(),
        Msg::StatementKindAnswerTo(question) => format!("질문 {question}에 대한 고객 답변").into(),
        Msg::StatementKindAnswer => "고객 답변".into(),
        Msg::StatementKindOpinion => "고객 의견".into(),
        Msg::CitedStatement(statement) => format!("고객 진술 {statement}").into(),
        Msg::CitedStatementKind { statement, kind } => {
            format!("고객 진술 {statement}({kind})").into()
        }
        Msg::StatementCorrected {
            statement,
            now,
            cited,
        } => format!("고객 진술 {statement}(현재 문구 v{now}, 인용한 문구 v{cited})").into(),
        Msg::StatementSuperseded { statement, head } => {
            format!("고객 진술 {statement}(진술 {head}로 대체됨)").into()
        }
        Msg::MeaningCorrection {
            concept,
            meaning,
            linked,
            current,
        } => format!("개념 {concept}, 의미 {meaning}: 연결한 v{linked}(현재 v{current})").into(),
        Msg::OpenConceptLink => "개념 열기".into(),
        Msg::ReviewHistory => "검토 이력".into(),
        Msg::ReviewEntry {
            previous,
            state,
            reviewer,
            at,
        } => {
            let previous = previous.unwrap_or_else(|| "기록됨".to_owned());
            format!("{previous} → {state} · {reviewer} · {at}").into()
        }
        Msg::ReviewResult(result) => match result {
            Some(result) => result.into(),
            None => "알 수 없음".into(),
        },
        Msg::ObjectionsHeading => "이의".into(),
        Msg::ObjectionRaised { status, by, at } => {
            format!("{status} · 제기: {by} · {at}").into()
        }
        Msg::ObjectionTarget { title, version } => {
            format!("대상 근거: {title} v{version}").into()
        }
        Msg::ObjectionMaintained { member, at } => {
            format!("{member}님이 입장을 유지함 · {at}").into()
        }
        Msg::ObjectionResolved { status, by, at } => {
            format!("{status} · 해결: {by} · {at}").into()
        }
        Msg::NoReasonRecorded => "기록된 이유 없음".into(),
        Msg::ObjectionCorrected {
            previous,
            state,
            result,
        } => format!("이의 제기 뒤 정정됨: {previous} → {state}, 결과 {result}").into(),
        Msg::ViewPreviousState => "검토 이력에서 이전 상태 보기".into(),
        Msg::RelationsHeading => "방향 있는 관계".into(),
        Msg::InvariantsHeading => "불변 조건".into(),
        Msg::InvariantSource(source) => format!("출처: {source}").into(),
        Msg::InvariantApplicability(applicability) => {
            format!("적용 범위: {applicability}").into()
        }
        Msg::ChangeHistory => "변경 이력".into(),
        Msg::ChangeVersion(version) => format!("버전 {version}").into(),
        Msg::ChangeStatement(statement) => format!("진술: {statement}").into(),
        Msg::ChangeReason(reason) => format!("이유: {reason}").into(),
        Msg::ChangedBy { who, at } => format!("{who}님이 {at}에 바꿈").into(),
        Msg::MaterialsHeading => "자료".into(),
        Msg::ShareAction => "공유".into(),
        Msg::EmptyNone => "아직 없음".into(),
        Msg::EvidenceEmpty => "아직 근거와 주장이 없습니다.".into(),
        Msg::EvidenceReliedOn(count) => format!("이 판단이 기대는 근거와 주장 ({count})").into(),
        Msg::SummaryEmpty => "요약에 판단·조건·이견이 아직 없습니다.".into(),
        Msg::FormInvalid(count) => format!("제출하지 않았습니다: 고칠 항목이 {count}개 있습니다.").into(),
        Msg::FormRejected(text) => format!("기록하지 않았습니다: {text}. 입력은 그대로 두었습니다.").into(),
        Msg::FormUnknown => "결과를 알 수 없습니다: 결과를 확인하지 못했습니다. 입력은 그대로 두었습니다. 다시 제출하면 같은 요청으로 확인합니다.".into(),
        Msg::FormUnconfirmedEdited => "앞의 제출이 아직 확인되지 않았습니다. 바꾸기 전에 그대로 다시 제출해 확인하세요.".into(),
        Msg::FormTopicUnavailable => "사안을 열 수 없음".into(),
        Msg::FormChooseExplicitly => "직접 고르세요".into(),
        Msg::RecordClaimFormName => "주장 기록하기".into(),
        Msg::RecordClaimSubmit => "주장 기록하기".into(),
        Msg::RecordClaimWorking => "기록하는 중…".into(),
        Msg::ClaimAudienceNote => "주장은 사안 구성원 모두에게 보이고 내 기여로 기록됩니다.".into(),
        Msg::ClaimBodyLabel => "주장 내용".into(),
        Msg::ClaimFormLabel => "기여 형태".into(),
        Msg::ClaimStateLabel => "검증 상태".into(),
        Msg::ClaimFormClaim => "주장".into(),
        Msg::ClaimFormOpinion => "의견".into(),
        Msg::ClaimFormInsight => "통찰".into(),
        Msg::ClaimStateVerified => "검증된 사실".into(),
        Msg::ClaimStateConditional => "조건부 가정".into(),
        Msg::ClaimStateIfPremise => "if 전제".into(),
        Msg::ClaimStateUncertainty => "불확실성".into(),
        Msg::ClaimStateHint => "조건부 가정에는 확인 조건이, 검증된 사실에는 검토 결과와 읽을 수 있는 근거가 필요합니다.".into(),
        Msg::ClaimConditionLabel => "확인 조건".into(),
        Msg::ClaimReviewResultLabel => "검토 결과".into(),
        Msg::ClaimScopeLabel => "유효 범위".into(),
        Msg::ClaimEvidenceLegend => "읽을 수 있는 근거".into(),
        Msg::ClaimCitationsLegend => "이 주장이 해석하는 고객 진술(선택)".into(),
        Msg::ClaimCitationsHelp => "고객 진술을 인용하면 이 주장이 고객의 말에 대한 팀의 해석으로 기록됩니다. 인용은 근거가 아닙니다. 검증된 사실에는 여전히 읽을 수 있는 근거가 필요합니다. 고객 중계의 고객 말은 바뀌지 않습니다.".into(),
        Msg::StatementChoice { statement, kind, date, recorder, version, superseded_by } => {
            let mut name = format!(
                "고객 진술 {statement} — {kind} · {date}에 말함 · 기록자 {recorder}"
            );
            if version > 1 {
                name.push_str(&format!(" · 문구 v{version}"));
            }
            if let Some(later) = superseded_by {
                name.push_str(&format!(" · 진술 {later}로 대체됨"));
            }
            name.into()
        }
        Msg::ClaimBodyRequired => "주장 내용을 입력하세요".into(),
        Msg::ClaimFormRequired => "기여 형태를 고르세요".into(),
        Msg::ClaimStateRequired => "검증 상태를 고르세요".into(),
        Msg::ClaimConditionRequired => "조건부 가정에는 확인 조건이 필요합니다".into(),
        Msg::ClaimReviewResultRequired => "검증된 사실에는 검토 결과가 필요합니다".into(),
        Msg::ClaimEvidenceRequired => "검증된 사실에는 읽을 수 있는 근거가 필요합니다".into(),
        Msg::ClaimTooManyCitations => "고객 진술은 8개까지 인용할 수 있습니다.".into(),
        Msg::ClaimRecorded => "주장을 기록했습니다.".into(),
        Msg::ServerSentence(text) => text.into(),
        Msg::ReviewClaimOpen => "이 주장 검토하기".into(),
        Msg::RaiseObjectionOpen => "반론 제기하기".into(),
        Msg::MaintainObjectionOpen => "이 반론 유지하기".into(),
        Msg::ResolveObjectionOpen => "이 반론 해결하기".into(),
        Msg::RevisePurposeOpen => "목적 수정하기".into(),
        Msg::ProposeInvariantOpen => "불변 조건 제안하기".into(),
        Msg::ReviseInvariantOpen => "이 불변 조건 수정하기".into(),
        Msg::RelateClaimsOpen => "두 주장 관계 짓기".into(),
        Msg::ReviewClaimFormName => "주장 검토".into(),
        Msg::ReviewClaimSubmit => "주장 검토".into(),
        Msg::RaiseObjectionFormName => "반론 제기".into(),
        Msg::RaiseObjectionSubmit => "반론 제기".into(),
        Msg::MaintainObjectionFormName => "반론 유지".into(),
        Msg::MaintainObjectionSubmit => "반론 유지".into(),
        Msg::ResolveObjectionFormName => "반론 해결".into(),
        Msg::ResolveObjectionSubmit => "반론 해결".into(),
        Msg::RevisePurposeFormName => "목적 수정".into(),
        Msg::RevisePurposeSubmit => "목적 수정".into(),
        Msg::ProposeInvariantFormName => "불변 조건 제안".into(),
        Msg::ProposeInvariantSubmit => "불변 조건 제안".into(),
        Msg::ReviseInvariantFormName => "불변 조건 수정".into(),
        Msg::ReviseInvariantSubmit => "불변 조건 수정".into(),
        Msg::RelateClaimsFormName => "주장 관계 기록".into(),
        Msg::RelateClaimsSubmit => "주장 관계 기록".into(),
        Msg::FormSubmitting => "제출하는 중…".into(),
        Msg::OutcomeClaimReviewed => "검토를 기록했습니다.".into(),
        Msg::OutcomeObjectionRaised => "반론을 제기했습니다.".into(),
        Msg::OutcomePositionMaintained => "입장을 기록했습니다.".into(),
        Msg::OutcomeResolutionRecorded => "해결을 기록했습니다.".into(),
        Msg::OutcomePurposeRevised => "목적을 수정했습니다.".into(),
        Msg::OutcomeInvariantProposed => "불변 조건을 제안했습니다.".into(),
        Msg::OutcomeInvariantRevised => "불변 조건을 수정했습니다.".into(),
        Msg::OutcomeRelationRecorded => "관계를 기록했습니다.".into(),
        Msg::ContributionAudienceNote => "기여는 사안 구성원 모두에게 보입니다.".into(),
        Msg::ObjectionAudienceNote => "공개 대상: 사안 구성원. 반론과 이유는 대상 근거가 비공개여도 사안 구성원 모두에게 보입니다.".into(),
        Msg::ObjectionTargetClaim { body, version } => format!("대상 주장: {body} · 버전 {version}").into(),
        Msg::PositionAudienceNote => "공개 대상: 사안 구성원. 팀 합의가 아니라 명시한 행동을 기록합니다.".into(),
        Msg::KnownReasonHelp => "알려진 이유는 선택입니다. 모르는 동기는 추정하지 않습니다.".into(),
        Msg::AcceptanceHelp => "수용하려면 사안 구성원 모두가 볼 수 있는 근거와 검토 결과가 필요합니다. 주장 내용이 아니라 검토 상태를 바로잡습니다.".into(),
        Msg::RelationDirectionHelp => "방향: 기준 주장이 대상 주장에 의존하거나 반박합니다. 모든 반박은 미해결로 남습니다.".into(),
        Msg::ReviewEvidenceHelp => "지금 읽을 수 있는 인용이 선택된 채 시작합니다. 선택을 풀면 그 인용이 빠집니다. 확인되지 않았거나 철회됐거나 열 수 없는 자료는 이어지지 않고, 내가 열 수 없는 기존 인용은 그대로 남습니다.".into(),
        Msg::ReviewCitationsHelp => "지금 인용이 선택된 채 시작합니다. 선택을 풀면 인용이 빠지고 고객 진술 자체는 바뀌지 않습니다.".into(),
        Msg::PurposeLabel => "목적".into(),
        Msg::ChangeReasonLabel => "변경 이유".into(),
        Msg::InvariantStatementLabel => "진술".into(),
        Msg::InvariantSourceLabel => "출처".into(),
        Msg::InvariantApplicabilityLabel => "적용 범위".into(),
        Msg::ObjectionTargetLabel => "반론 대상 근거".into(),
        Msg::ObjectionTargetClaimOnly => "주장만(인용 대상 없음)".into(),
        Msg::ObjectionReasonLabel => "이유".into(),
        Msg::KnownReasonLabel => "알려진 이유".into(),
        Msg::ResolutionLabel => "해결".into(),
        Msg::ResolutionAccepted => "수용".into(),
        Msg::ResolutionUnresolved => "미해결".into(),
        Msg::ResolutionRejected => "거절".into(),
        Msg::FromClaimLabel => "기준 주장".into(),
        Msg::RelationKindLabel => "관계 종류".into(),
        Msg::ToClaimLabel => "대상 주장".into(),
        Msg::RelationDependsOn => "의존".into(),
        Msg::RelationDisputes => "반박".into(),
        Msg::ReviewResultRequired => "검토 결과를 입력하세요".into(),
        Msg::ObjectionReasonRequired => "반론 이유를 입력하세요".into(),
        Msg::ResolutionRequired => "해결을 고르세요".into(),
        Msg::AcceptanceEvidenceRequired => "반론을 수용하려면 읽을 수 있는 근거가 필요합니다".into(),
        Msg::PurposeRequired => "목적을 입력하세요".into(),
        Msg::ChangeReasonRequired => "변경 이유를 입력하세요".into(),
        Msg::InvariantStatementRequired => "불변 조건 진술을 입력하세요".into(),
        Msg::InvariantSourceRequired => "불변 조건 출처를 입력하세요".into(),
        Msg::InvariantApplicabilityRequired => "불변 조건 적용 범위를 입력하세요".into(),
        Msg::ClaimChoiceRequired => "주장을 고르세요.".into(),
        Msg::RelationKindRequired => "관계 종류를 고르세요".into(),
        Msg::SelfRelation => "주장은 자기 자신과 관계 지을 수 없습니다".into(),
    }
}
