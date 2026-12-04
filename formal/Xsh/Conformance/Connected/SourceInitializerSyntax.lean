import Xsh.Conformance.Connected.SourceAdmission
namespace Xsh.Conformance.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Typing.Connected

-- The expression parser creates value blocks only as singleton conditional arms.
-- Statement-level effect regions may contain arbitrary admitted statements, so
-- they are traversed separately when checking binding initializers.
mutual
  def expressionPureSyntax : Expr → Bool
    | .literal _ | .ident _ => true
    | .field base _ | .tryExpr base => expressionPureSyntax base
    | .binary _ left right => expressionPureSyntax left && expressionPureSyntax right
    | .call target arguments => expressionPureSyntax target && argumentsPureSyntax arguments
    | .record fields => fieldsPureSyntax fields
    | .ifExpr branches otherwise => branchesPureSyntax branches && expressionPureSyntax otherwise
    | .valueBlock body => expressionBodyPureSyntax body
    | _ => false
  def argumentsPureSyntax : List CallArgument → Bool
    | [] => true
    | .positional value :: rest => expressionPureSyntax value && argumentsPureSyntax rest
    | _ => false
  def fieldsPureSyntax : List RecordField → Bool
    | [] => true
    | .named _ value :: rest => expressionPureSyntax value && fieldsPureSyntax rest
    | _ => false
  def branchesPureSyntax : List (Expr × Expr) → Bool
    | [] => true
    | (condition, value) :: rest => expressionPureSyntax condition && expressionPureSyntax value && branchesPureSyntax rest
  def expressionBodyPureSyntax : List Statement → Bool
    | [statement] => expressionArmPureSyntax statement
    | _ => false
  def expressionArmPureSyntax : Statement → Bool
    | .tailName _ => true
    | .expression value => expressionPureSyntax value
    | _ => false
end

def expressionArm (expression : Expr) : Statement :=
  match expression with | .ident name => .tailName name | _ => .expression expression

theorem expression_arm_pure (expression : Expr) (safe : expressionPureSyntax expression = true) :
    expressionBodyPureSyntax [expressionArm expression] = true := by
  cases expression <;> try exact safe <;> rfl

def ExpressionParserInvariant (fuel : Nat) : Prop :=
  (∀ names minimum tokens output remaining, parseExpression fuel names minimum tokens = .ok (output, remaining) →
    expressionPureSyntax output.expression = true) ∧
  (∀ names tokens output remaining, parseAtom fuel names tokens = .ok (output, remaining) →
    expressionPureSyntax output.expression = true) ∧
  (∀ names base tokens output remaining, expressionPureSyntax base.expression = true →
    parsePostfix fuel names base tokens = .ok (output, remaining) → expressionPureSyntax output.expression = true) ∧
  (∀ names minimum base tokens output remaining, expressionPureSyntax base.expression = true →
    parseBinaryTail fuel names minimum base tokens = .ok (output, remaining) → expressionPureSyntax output.expression = true) ∧
  (∀ names tokens arguments nodes statements close remaining,
    parseCallArguments fuel names tokens = .ok (arguments, nodes, statements, close, remaining) →
    argumentsPureSyntax arguments = true) ∧
  (∀ names tokens fields nodes statements close remaining,
    parseRecordFields fuel names tokens = .ok (fields, nodes, statements, close, remaining) →
    fieldsPureSyntax fields = true)

theorem expression_parser_invariant (fuel : Nat) : ExpressionParserInvariant fuel := by
  induction fuel with
  | zero => simp [ExpressionParserInvariant, parseExpression, parseAtom, parsePostfix, parseBinaryTail, parseCallArguments, parseRecordFields]
  | succ fuel ih =>
    rcases ih with ⟨ihExpression, ihAtom, ihPostfix, ihBinary, ihArguments, ihFields⟩
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro names minimum tokens output remaining accepted
      simp [parseExpression, except_bind_ok] at accepted
      obtain ⟨first, rest, atom, second, after, postfixAccepted, binaryAccepted⟩ := accepted
      exact ihBinary names minimum second after output remaining (ihPostfix names first rest second after
        (ihAtom names tokens first rest atom) postfixAccepted) binaryAccepted
    · intro names tokens output remaining accepted
      cases tokens with
      | nil => simp [parseAtom] at accepted
      | cons token rest =>
        cases token with
        | mk kind site =>
          cases kind <;> simp [parseAtom, locatedExpression, except_bind_ok, pure, Except.pure] at accepted
          case integer => rcases accepted with ⟨rfl, rfl⟩; rfl
          case string => rcases accepted with ⟨rfl, rfl⟩; rfl
          case word text =>
            by_cases yes : text = "true"
            · subst text
              simp at accepted
              rcases accepted with ⟨rfl, rfl⟩
              rfl
            · by_cases no : text = "false"
              · subst text
                simp at accepted
                rcases accepted with ⟨rfl, rfl⟩
                rfl
              · by_cases conditional : text = "if"
                · subst text
                  simp [except_bind_ok, pure, Except.pure] at accepted
                  obtain ⟨condition, afterCondition, conditionParsed, yesOpen, afterOpen, _, yesValue, afterYes,
                    yesParsed, yesClose, afterYesClose, _, elseToken, afterElse, _, noOpen, afterElseOpen, _,
                    noValue, afterNo, noParsed, close, _, same⟩ := accepted
                  subst output
                  have conditionSafe := ihExpression names 0 rest condition afterCondition conditionParsed
                  have yesSafe := expression_arm_pure yesValue.expression
                    (ihExpression names 0 afterOpen yesValue afterYes yesParsed)
                  have noSafe := expression_arm_pure noValue.expression
                    (ihExpression names 0 afterElseOpen noValue afterNo noParsed)
                  simp [expressionPureSyntax, branchesPureSyntax, conditionSafe]
                  constructor
                  · exact yesSafe
                  · exact noSafe
                · simp [yes, no, conditional] at accepted
                  split at accepted <;> simp_all
                  split at accepted <;> simp_all [expressionPureSyntax]
                  rcases accepted with ⟨rfl, rfl⟩
                  rfl
          case symbol text =>
            by_cases record : text = "{"
            · subst text
              simp [except_bind_ok, pure, Except.pure] at accepted
              obtain ⟨fields, nodes, statements, close, parsed, same⟩ := accepted
              subst output
              exact ihFields names rest fields nodes statements close remaining parsed
            · simp [record] at accepted
    · intro names base tokens output remaining baseSafe accepted
      cases tokens with
      | nil =>
        simp [parsePostfix, pure, Except.pure] at accepted
        rcases accepted with ⟨rfl, rfl⟩
        exact baseSafe
      | cons token rest =>
        cases token with
        | mk kind site =>
          cases kind <;> simp [parsePostfix, pure, Except.pure] at accepted
          all_goals try solve | rcases accepted with ⟨rfl, rfl⟩; exact baseSafe
          case symbol text =>
            by_cases dot : text = "."
            · subst text
              simp [except_bind_ok, pure, Except.pure] at accepted
              obtain ⟨name, label, after, found, checked⟩ := accepted
              cases after with
              | nil =>
                simp at checked
                apply ihPostfix names _ [] output remaining ?_ checked
                simpa [locatedExpression, expressionPureSyntax] using baseSafe
              | cons next tail =>
                simp at checked
                repeat' (split at checked <;> try simp [throwThe, MonadExceptOf.throw, Bind.bind, Except.bind] at checked)
                all_goals apply ihPostfix names _ (next :: tail) output remaining ?_ checked
                all_goals simpa [locatedExpression, expressionPureSyntax] using baseSafe
            · by_cases call : text = "("
              · subst text
                simp [except_bind_ok, pure, Except.pure] at accepted
                obtain ⟨arguments, nodes, statements, close, after, parsed, checked⟩ := accepted
                apply ihPostfix names _ after output remaining ?_ checked
                simp [locatedExpression, expressionPureSyntax, baseSafe,
                  ihArguments names rest arguments nodes statements close after parsed]
              · by_cases question : text = "?"
                · subst text
                  simp [except_bind_ok, pure, Except.pure] at accepted
                  split at accepted
                  · apply ihPostfix names _ rest output remaining ?_ accepted
                    simpa [locatedExpression, expressionPureSyntax] using baseSafe
                  · contradiction
                · simp [dot, call, question] at accepted
                  rcases accepted with ⟨rfl, rfl⟩
                  exact baseSafe
    · intro names minimum base tokens output remaining baseSafe accepted
      cases tokens with
      | nil =>
        simp [parseBinaryTail, pure, Except.pure] at accepted
        rcases accepted with ⟨rfl, rfl⟩
        exact baseSafe
      | cons token rest =>
        cases found : binaryToken token.kind with
        | none =>
          simp [parseBinaryTail, found, pure, Except.pure] at accepted
          rcases accepted with ⟨rfl, rfl⟩
          exact baseSafe
        | some pair =>
          obtain ⟨operator, precedence⟩ := pair
          by_cases below : precedence < minimum
          · simp [parseBinaryTail, found, below, pure, Except.pure] at accepted
            rcases accepted with ⟨rfl, rfl⟩
            exact baseSafe
          · by_cases invalid : comparisonOperator operator && hasTopComparison base.expression
            · simp [parseBinaryTail, found, below, invalid] at accepted
            · simp [parseBinaryTail, found, below, invalid, except_bind_ok] at accepted
              obtain ⟨right, after, parsed, checked⟩ := accepted
              split at checked
              · simp [Bind.bind, Except.bind] at checked
              · apply ihBinary names minimum _ after output remaining ?_ checked
                simp [locatedExpression, expressionPureSyntax, baseSafe,
                  ihExpression names (precedence + 1) rest right after parsed]
    · intro names tokens arguments nodes statements close remaining accepted
      cases tokens with
      | nil => simp [parseCallArguments] at accepted
      | cons token rest =>
        by_cases done : token.kind = .symbol ")"
        · simp [parseCallArguments, done, pure, Except.pure] at accepted
          rcases accepted with ⟨rfl, rfl, rfl, rfl, rfl⟩
          rfl
        · simp [parseCallArguments, done, except_bind_ok] at accepted
          obtain ⟨value, afterValue, parsed, accepted⟩ := accepted
          have valueSafe := ihExpression names 0 (token :: rest) value afterValue parsed
          cases afterValue with
          | nil => simp at accepted
          | cons next suffix =>
            by_cases closed : next.kind = .symbol ")"
            · simp [closed, pure, Except.pure] at accepted
              rcases accepted with ⟨rfl, rfl, rfl, rfl, rfl⟩
              simpa [argumentsPureSyntax] using valueSafe
            · by_cases comma : next.kind = .symbol ","
              · simp [closed, comma, except_map_ok] at accepted
                obtain ⟨others, otherNodes, otherStatements, final, rest, parsedOthers, sameArguments, _⟩ := accepted
                rw [← sameArguments]
                simp [argumentsPureSyntax, valueSafe,
                  ihArguments names suffix others otherNodes otherStatements final rest parsedOthers]
              · simp [closed, comma] at accepted
    · intro names tokens fields nodes statements close remaining accepted
      cases tokens with
      | nil => simp [parseRecordFields] at accepted
      | cons token rest =>
        by_cases done : token.kind = .symbol "}"
        · simp [parseRecordFields, done, pure, Except.pure] at accepted
          rcases accepted with ⟨rfl, rfl, rfl, rfl, rfl⟩
          rfl
        · simp [parseRecordFields, done, except_bind_ok] at accepted
          obtain ⟨name, label, afterName, named, colon, afterColon, colonParsed, value, afterValue, parsed, accepted⟩ := accepted
          have valueSafe := ihExpression names 0 afterColon value afterValue parsed
          cases afterValue with
          | nil => simp at accepted
          | cons next suffix =>
            by_cases closed : next.kind = .symbol "}"
            · simp [closed, pure, Except.pure] at accepted
              rcases accepted with ⟨rfl, rfl, rfl, rfl, rfl⟩
              simpa [fieldsPureSyntax] using valueSafe
            · by_cases comma : next.kind = .symbol ","
              · simp [closed, comma, except_map_ok] at accepted
                obtain ⟨others, otherNodes, otherStatements, final, rest, parsedOthers, sameFields, _⟩ := accepted
                rw [← sameFields]
                simp [fieldsPureSyntax, valueSafe,
                  ihFields names suffix others otherNodes otherStatements final rest parsedOthers]
              · simp [closed, comma] at accepted
mutual
  def sourceStatementInitializersSafe : Statement → Bool
    | .binding _ _ _ value | .assign _ _ value => expressionPureSyntax value
    | .returnValue value => sourceOptionalExpressionSafe value
    | .tailName _ => true
    | .expression value => sourceEvaluatedInitializersSafe value
    | .ifStmt branches otherwise => sourceStatementBranchesSafe branches && sourceOptionalBlockSafe otherwise
    | .assert condition _ => expressionPureSyntax condition
    | _ => false
  def sourceOptionalExpressionSafe : Option Expr → Bool
    | some value => expressionPureSyntax value
    | none => false
  def sourceEvaluatedInitializersSafe : Expr → Bool
    | .valueBlock body => expressionPureSyntax (.valueBlock body) || sourceBlockInitializersSafe body
    | value => expressionPureSyntax value
  def sourceOptionalBlockSafe : Option (List Statement) → Bool
    | some body => sourceBlockInitializersSafe body
    | none => true
  def sourceBlockInitializersSafe : List Statement → Bool
    | [] => true
    | statement :: rest => sourceStatementInitializersSafe statement && sourceBlockInitializersSafe rest
  def sourceStatementBranchesSafe : List (Expr × List Statement) → Bool
    | [] => true
    | (condition, body) :: rest => expressionPureSyntax condition && sourceBlockInitializersSafe body &&
        sourceStatementBranchesSafe rest
end

theorem pure_expression_statement_safe (expression : Expr) (safe : expressionPureSyntax expression = true) :
    sourceStatementInitializersSafe (.expression expression) = true := by
  cases expression <;> simp [sourceStatementInitializersSafe, sourceEvaluatedInitializersSafe, expressionPureSyntax] at * <;> first | exact safe | exact Or.inl safe

def StatementParserInvariant (fuel : Nat) : Prop :=
  (∀ names tokens parsed, parseStatement fuel names tokens = .ok parsed →
    sourceStatementInitializersSafe parsed.statement = true) ∧
  (∀ names tokens parsed, parseStatementPart fuel names tokens = .ok parsed →
    sourceStatementInitializersSafe parsed.statement = true) ∧
  (∀ names tokens body expressions statements regions close remaining,
    parseBlock fuel names tokens = .ok (body, expressions, statements, regions, close, remaining) →
    sourceBlockInitializersSafe body = true)

theorem parse_statement_safe_of_part (fuel : Nat)
    (partSafe : ∀ names tokens parsed, parseStatementPart fuel names tokens = .ok parsed →
      sourceStatementInitializersSafe parsed.statement = true)
    (names : List String) (tokens : List SourceToken) (parsed : LocatedStatementPart)
    (accepted : parseStatement (fuel + 1) names tokens = .ok parsed) :
    sourceStatementInitializersSafe parsed.statement = true := by
  simp [parseStatement, except_bind_ok] at accepted
  obtain ⟨value, part, remainder⟩ := accepted
  cases first : tokens.head? with
  | none => simp [first, throwThe, MonadExceptOf.throw] at remainder
  | some first =>
    cases last : (tokens.take (tokens.length - value.remaining.length)).getLast? with
    | none => simp [first, last, throwThe, MonadExceptOf.throw] at remainder
    | some last =>
      simp [first, last, pure, Except.pure] at remainder
      rw [← remainder]
      exact partSafe names tokens value part

theorem parse_block_safe_of_rec (fuel : Nat)
    (statementSafe : ∀ names tokens parsed, parseStatement fuel names tokens = .ok parsed →
      sourceStatementInitializersSafe parsed.statement = true)
    (blockSafe : ∀ names tokens body expressions statements regions close remaining,
      parseBlock fuel names tokens = .ok (body, expressions, statements, regions, close, remaining) →
      sourceBlockInitializersSafe body = true)
    (names : List String) (tokens : List SourceToken) (body : List Statement)
    (expressions : List (SourceSite × Expr)) (statements : List (SourceSite × Statement))
    (regions : List SourceEffectRegion) (close : SourceToken) (remaining : List SourceToken)
    (accepted : parseBlock (fuel + 1) names tokens = .ok (body, expressions, statements, regions, close, remaining)) :
    sourceBlockInitializersSafe body = true := by
  cases dropped : dropSeparators tokens with
  | nil => simp [parseBlock, dropped] at accepted
  | cons token rest =>
    by_cases done : token.kind = .symbol "}"
    · simp [parseBlock, dropped, done] at accepted
      rcases accepted with ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩
      rfl
    · simp [parseBlock, dropped, done, except_bind_ok] at accepted
      obtain ⟨value, statementParsed, checked⟩ := accepted
      have firstSafe := statementSafe names (token :: rest) value statementParsed
      cases suffix : value.remaining with
      | nil => simp [suffix] at checked
      | cons separator tail =>
        simp only [suffix] at checked
        repeat' (split at checked <;> try simp [throwThe, MonadExceptOf.throw, Bind.bind, Except.bind,
          except_bind_ok, except_map_ok, pure, Except.pure] at checked)
        all_goals try simp_all
        all_goals
          obtain ⟨sameBody, _⟩ := checked
          rw [← sameBody]
          simp only [sourceBlockInitializersSafe, firstSafe, Bool.true_and]
        all_goals
          apply blockSafe names (separator :: tail) _ _ _ _ _ _
          assumption

theorem parse_statement_part_safe_of_block (fuel : Nat)
    (blockSafe : ∀ names tokens body expressions statements regions close remaining,
      parseBlock fuel names tokens = .ok (body, expressions, statements, regions, close, remaining) →
      sourceBlockInitializersSafe body = true)
    (names : List String) (tokens : List SourceToken) (parsed : StatementPart)
    (accepted : parseStatementPart (fuel + 1) names tokens = .ok parsed) :
    sourceStatementInitializersSafe parsed.statement = true := by
  have expressionSafe := (expression_parser_invariant fuel).1
  cases tokens with
  | nil => simp [parseStatementPart] at accepted
  | cons token rest =>
    cases token with
    | mk kind site =>
      cases kind <;> simp [parseStatementPart, except_bind_ok, except_map_ok, pure, Except.pure] at accepted
      all_goals try
        obtain ⟨value, after, expressionParsed, same⟩ := accepted
        subst parsed
        have safe := expressionSafe names 0 _ value after expressionParsed
        exact pure_expression_statement_safe value.expression safe
      case word text =>
        by_cases isLet : text = "let"
        · subst text
          simp [except_bind_ok, pure, Except.pure] at accepted
          obtain ⟨name, label, afterName, _, annotation, afterType, _, equals, afterEquals, _, value, afterValue, parsedValue, same⟩ := accepted
          subst parsed
          exact expressionSafe names 0 afterEquals value afterValue parsedValue
        · by_cases isVar : text = "var"
          · subst text
            simp [except_bind_ok, pure, Except.pure] at accepted
            obtain ⟨name, label, afterName, _, annotation, afterType, _, equals, afterEquals, _, value, afterValue, parsedValue, same⟩ := accepted
            subst parsed
            exact expressionSafe names 0 afterEquals value afterValue parsedValue
          · by_cases isReturn : text = "return"
            · subst text
              simp [except_bind_ok, pure, Except.pure] at accepted
              obtain ⟨value, afterValue, parsedValue, same⟩ := accepted
              subst parsed
              exact expressionSafe names 0 rest value afterValue parsedValue
            · by_cases isAssert : text = "assert"
              · subst text
                simp [except_bind_ok, pure, Except.pure] at accepted
                obtain ⟨value, afterValue, parsedValue, same⟩ := accepted
                subst parsed
                exact expressionSafe names 0 rest value afterValue parsedValue
              · by_cases isIf : text = "if"
                · subst text
                  simp [except_bind_ok, pure, Except.pure] at accepted
                  obtain ⟨condition, afterCondition, conditionParsed, openToken, afterOpen, _,
                    yesBody, yesNodes, yesStatements, yesRegions, yesClose, afterYes, yesParsed, checked⟩ := accepted
                  have conditionSafe := expressionSafe names 0 rest condition afterCondition conditionParsed
                  have yesSafe := blockSafe names afterOpen yesBody yesNodes yesStatements yesRegions yesClose afterYes yesParsed
                  cases afterYes with
                  | nil =>
                    simp at checked
                    subst parsed
                    simp [sourceStatementInitializersSafe, sourceStatementBranchesSafe, sourceOptionalBlockSafe, conditionSafe, yesSafe]
                  | cons next suffix =>
                    simp at checked
                    by_cases hasElse : next.kind = .word "else"
                    · simp [hasElse, except_bind_ok] at checked
                      obtain ⟨elseOpen, afterElseOpen, _, noBody, noNodes, noStatements, noRegions, noClose,
                        afterNo, noParsed, same⟩ := checked
                      subst parsed
                      have noSafe := blockSafe names afterElseOpen noBody noNodes noStatements noRegions noClose afterNo noParsed
                      simp [sourceStatementInitializersSafe, sourceStatementBranchesSafe, sourceOptionalBlockSafe, conditionSafe, yesSafe, noSafe]
                    · simp [hasElse] at checked
                      subst parsed
                      simp [sourceStatementInitializersSafe, sourceStatementBranchesSafe, sourceOptionalBlockSafe, conditionSafe, yesSafe]
                · simp [isLet, isVar, isReturn, isAssert, isIf] at accepted
                  split at accepted
                  next effects last openToken afterOpen region =>
                    simp [except_bind_ok, pure, Except.pure] at accepted
                    obtain ⟨body, bodyNodes, bodyStatements, regions, close, suffix, blockParsed, same⟩ := accepted
                    subst parsed
                    have safe := blockSafe names afterOpen body bodyNodes bodyStatements regions close suffix blockParsed
                    simp [sourceStatementInitializersSafe, sourceEvaluatedInitializersSafe, safe]
                  next region =>
                    cases rest with
                    | nil => simp [throwThe, MonadExceptOf.throw] at accepted
                    | cons next tail =>
                      repeat' (split at accepted <;> try simp [throwThe, MonadExceptOf.throw, Bind.bind, Except.bind,
                        except_bind_ok, except_map_ok, pure, Except.pure] at accepted)
                      all_goals subst parsed
                      all_goals try rfl
                      all_goals first
                        | (apply pure_expression_statement_safe; apply expressionSafe; assumption)
                        | (apply expressionSafe; assumption)

theorem statement_parser_invariant (fuel : Nat) : StatementParserInvariant fuel := by
  induction fuel with
  | zero =>
    simp [StatementParserInvariant, parseStatement, parseStatementPart, parseBlock]
  | succ fuel ih =>
    obtain ⟨statementSafe, partSafe, blockSafe⟩ := ih
    exact ⟨parse_statement_safe_of_part fuel partSafe,
      parse_statement_part_safe_of_block fuel blockSafe,
      parse_block_safe_of_rec fuel statementSafe blockSafe⟩

theorem parsed_function_initializers_safe (fuel : Nat) (names : List String)
    (tokens : List SourceToken) (function : SourceFunction) (remaining : List SourceToken)
    (accepted : parseFunction fuel names tokens = .ok (function, remaining)) :
    sourceBlockInitializersSafe function.body = true := by
  simp only [parseFunction] at accepted
  repeat' (split at accepted <;> try simp [throwThe, MonadExceptOf.throw, Bind.bind, Except.bind,
    except_bind_ok, except_map_ok, pure, Except.pure] at accepted)
  all_goals
    obtain ⟨same, _⟩ := accepted
    subst function
    apply (statement_parser_invariant fuel).2.2
    assumption

theorem parsed_declarations_function_initializers_safe (fuel : Nat) (names : List String)
    (tokens : List SourceToken) (declarations : List SourceDeclaration)
    (accepted : parseDeclarations fuel names tokens = .ok declarations)
    (function : SourceFunction) (member : .function function ∈ declarations) :
    sourceBlockInitializersSafe function.body = true := by
  induction fuel generalizing tokens declarations with
  | zero => simp [parseDeclarations] at accepted
  | succ fuel ih =>
    cases dropped : dropSeparators tokens with
    | nil => simp [parseDeclarations, dropped] at accepted; subst declarations; simp at member
    | cons token rest =>
      simp only [parseDeclarations, dropped] at accepted
      split at accepted
      · simp [except_bind_ok, pure, Except.pure] at accepted
        obtain ⟨first, afterFirst, parsedFirst, following, parsedFollowing, same⟩ := accepted
        subst declarations
        simp only [List.mem_cons] at member
        rcases member with same | later
        · cases same
          exact parsed_function_initializers_safe fuel names _ _ afterFirst parsedFirst
        · exact ih _ _ parsedFollowing later
      · simp only [except_bind_ok] at accepted
        obtain ⟨parsed, statementParsed, accepted⟩ := accepted
        repeat' (split at accepted <;> try simp [throwThe, MonadExceptOf.throw, Bind.bind, Except.bind,
          except_bind_ok, except_map_ok, pure, Except.pure] at accepted)
        all_goals subst declarations
        all_goals simp at member
        all_goals try contradiction
        all_goals apply ih <;> assumption

theorem admitted_function_initializers_safe (source : Nat) (text : String) (unit : SourceUnit)
    (accepted : admitSource source text = .ok unit) (function : SourceFunction)
    (member : .function function ∈ unit.declarations) :
    sourceBlockInitializersSafe function.body = true := by
  obtain ⟨tokens, _, _, names, declarations⟩ := admitted_source_has_tokenization source text unit accepted
  exact parsed_declarations_function_initializers_safe _ _ _ _ declarations function member

end Xsh.Conformance.Connected
