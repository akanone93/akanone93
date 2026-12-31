// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Verifies: SEC-034.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/stream_session.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';

void main() {
  test('a stream retries an unknown key and no altered message', () {
    DataFailure failure(PluxErrorCode code, [int status = 0]) =>
        DataFailure(ActionErrorKind.http, code, '', status: status);
    expect(streamRetryable(failure(PluxErrorCode.dataHttpError, 421)), isTrue);
    expect(streamRetryable(failure(PluxErrorCode.dataHttpError, 403)), isFalse);
    expect(
      streamRetryable(failure(PluxErrorCode.applicationAnswerRefused)),
      isFalse,
    );
  });
}
