---
id: 2
type: story
title: "파일럿 프로필 tracer: HTTPS와 Secure 쿠키로 로그인에서 사안 열기까지 (시험 CA로 구축·검증)"
parent: epic-pilot-readiness
covers: [P2]
after: [1, 14.1]
refined: true
hitl: false
risk: high
---

# 파일럿 프로필 tracer: HTTPS와 Secure 쿠키로 로그인에서 사안 열기까지 (시험 CA로 구축·검증)

## Description

파일럿 참가자는 사설망의 HTTPS 주소에서 로컬 계정으로 로그인하고 자신의 사안을 연다. 에이전트는 Compose 역방향 프록시에서 TLS를 종료하는 파일럿 프로필을 만들고, 임시 CA와 시험 호스트 이름의 인증서로 합성 사안에서 같은 프로필을 검증하며, 참가자 기기의 CA 신뢰 설치와 인증서 갱신 절차를 문서로 쓴다. 실제 호스트 이름과 내부 CA가 발급한 인증서 체인·개인 키를 지정하고 실제 브라우저에서 확인하는 일은 사람의 몫이며 13.15가 맡는다(2026-12-12 분할). 이 티켓은 실제 값을 기다리지 않는다.

## Acceptance Criteria

Verify: 시험 CA를 신뢰하는 클라이언트로 HTTPS 로그인, 사안 열기, 진행 응답과 알림을 확인한다. 로그인 응답의 쿠키 속성, 평문 요청 결과, 파일럿의 유효 Compose 설정을 함께 확인한다.

1. **사설망 HTTPS 접속**
   **Given** 시험 호스트 이름과 그 이름에 맞는 인증서 체인·키를 프로필에 지정했다.
   **When** 시험 CA를 신뢰하는 클라이언트가 파일럿 주소의 로그인 화면을 연다.
   **Then** 인증서 검증을 끄지 않아도 해당 이름으로 HTTPS 연결이 성립한다.
   **And** 인증서나 키를 빼고 새로 시작하면 파일럿 로그인 화면이 평문으로 열리지 않는다.
2. **세션 발급과 사안 열기**
   **Given** 로컬 시험 계정에 열 수 있는 합성 사안이 하나 있다.
   **When** 새 브라우저에서 HTTPS로 로그인하고 목록에서 그 사안을 연다.
   **Then** 로그인 응답의 `ip_session` 쿠키에 `Path=/`, `HttpOnly`, `SameSite=Strict`, `Secure`, `Max-Age=43200`이 있다.
   **And** 다시 로그인하지 않아도 선택한 사안의 제목과 내용이 보인다.
3. **평문 로그인 차단**
   **Given** 파일럿이 실행 중이고 시험 클라이언트에는 세션이 없다.
   **When** 유효한 시험 계정으로 파일럿 주소에 평문 HTTP 로그인 요청을 보낸다.
   **Then** 연결이 거절되거나 프록시가 앱에 요청을 넘기지 않고 거절 또는 HTTPS 전환을 응답한다. 전환을 따라가지 않은 요청에는 `ip_session`이 발급되지 않는다.
   **And** 같은 클라이언트에서 앱의 HTTP 포트로 직접 연결할 수 없다.
4. **최종 결과 전 진행 표시**
   **Given** 합성 사안에서 최종 응답을 기다리게 할 수 있는 시험 모델을 사용한다.
   **When** HTTPS를 거쳐 진행 단계를 제공하는 모델 작업을 요청한다.
   **Then** 최종 응답을 풀어 주기 전에 클라이언트가 진행 단계를 받는다.
5. **연결을 유지한 채 알림 수신**
   **Given** 참가자가 HTTPS로 사안의 실시간 알림을 구독했다.
   **When** 다른 참가자가 그 구독에 통지할 변경을 남긴다.
   **Then** 구독을 닫거나 화면을 새로 고치지 않아도 기존 연결에서 알림이 도착한다.
6. **connector 없는 배포**
   **Given** 커밋된 파일럿 프로필에 인증서 등 필수 입력만 제공했다.
   **When** 별도 override 없이 파일럿 설정을 펼쳐 기동한다.
   **Then** 파일럿 앱에 `IDEAPOT_CONNECTORS_CONFIG`가 설정되지 않는다. 시험 연결이나 connector 자격 증명 없이 로그인과 사안 열기가 된다.

## Boundaries

- 사설망 HTTP 데모와 기존 PG·Turso e2e 프로필은 그대로 쓴다. 파일럿에서만 `COOKIE_SECURE=true`를 강제한다.
- 프록시 뒤에서도 쓰기 요청의 Origin 검사, 사안 접근 권한, 세션 만료와 로그아웃 폐기를 유지한다. 세션 쿠키의 `SameSite=Strict`를 다른 쿠키에 적용하지 않는다.
- 실제 호스트의 인증서·키와 시험용 인증서·키는 커밋하지 않는다. 실제 팀 자료를 쓰지 않는다. 시험 connector는 11.14에서 커밋하지 않는 override로만 더한다.
- DF-8의 RustFS endpoint와 버전은 배포 기록에 남긴다. endpoint 주입과 운영·롤백은 13.11, 복구 연습은 13.3의 범위다.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md, P2 및 Notes의 connector 제한·엔트리 2 요구사항
- 결정 — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, DF-2·DF-8
- 아키텍처 — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, Consistency Conventions의 인증·컨테이너 및 Deferred의 배포·운영 envelope
- 후속 티켓 — _bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml, 엔트리 14

## Notes

- 현재 `crates/server/src/auth.rs`의 로그인 처리는 세션을 발급한 뒤 쿠키 속성을 붙인다. 로그아웃은 같은 속성으로 `Max-Age=0`을 보낸다. `crates/server/src/main.rs`는 `COOKIE_SECURE`가 정확히 `true`일 때만 `Secure`를 켠다. 이 설정만으로 평문 로그인을 막지는 않는다.
- 현재 `docker-compose.yml`의 기본 앱은 `8080:8080`을 게시한다. `COOKIE_SECURE` 기본값은 `false`다. 파일럿은 기본 앱의 게시 포트를 상속해 노출하지 않는다.
- Assumption: 파일럿은 사설망 주소의 443번만 게시하고 80번은 닫는다. 앱의 8080번은 Compose 내부에서만 쓴다. 인증서 체인과 개인 키를 프록시에 읽기 전용으로 마운트한다.
- Assumption: 에이전트는 스크립트로 임시 CA와 `pilot.test`용 인증서를 만들고 시험 클라이언트에서만 그 CA를 신뢰한다. e2e로 사안을 열고, curl로 인증서를 검증하며 쿠키 속성과 평문 차단을 확인한다. 쿠키 값과 비밀번호는 증거에 남기지 않는다.
- 계획 승인 시 에이전트가 프록시 제품과 고정 버전, CA 신뢰 배포·갱신 절차를 제시한다. 진행 응답과 알림에 적용할 버퍼링·캐시·압축·flush·유휴 시간 제한도 명시한다.
- 운영자가 제공할 사설망 호스트 이름과 그 이름의 인증서 체인·키 파일 경로는 13.15의 입력이다. 실제 값은 이 티켓의 선행 조건이 아니다.
- 위험도 높음: 평문 로그인 경로가 남으면 사설망에서도 자격 증명이 노출된다. 수용 기준과 별도의 확인은 13.15가 한다: 운영자가 실제 참가자 브라우저에서 내부 CA를 신뢰한 상태로 파일럿 호스트를 열어 인증서 경고 없이 로그인과 사안 열기가 되고 세션 쿠키에 `Secure`가 있는지 확인한다.
