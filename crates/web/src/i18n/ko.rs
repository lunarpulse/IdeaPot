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
    }
}
